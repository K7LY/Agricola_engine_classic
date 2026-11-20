use super::*;

fn tax() -> CardId {
    CardId::try_from(108054).unwrap()
}

#[test]
fn g_tax_collector_printed_contract() {
    let card = cards::card(tax()).unwrap();
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.play_disposition, cards::PlayDisposition::Keep);
    assert_eq!(cards::metadata(tax()).min_players, Some(3));
    assert_eq!(card.abilities.len(), 2);
    assert_eq!(card.abilities[0].execution, abilities::Execution::Mandatory);
    assert_eq!(card.abilities[1].execution, abilities::Execution::Optional);
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("tax-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..160 {
        if stop(game) {
            return;
        }
        let command = game.recommend().unwrap();
        apply(game, command);
    }
    panic!("bounded Tax Collector operation");
}
fn finish(game: &mut Game) {
    until(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
fn activate(game: &mut Game, player: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            game.card_play_conditions(
                player,
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
            ),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(
            prepared,
            event,
            game.card_farm_facts(player),
            cards::CardPlayTiming::Ordinary,
        )
        .unwrap();
}
fn fixture(food: u32) -> Game {
    let seed = (0..100)
        .find(|&seed| shuffled_round_order(seed)[0] == "major_or_minor")
        .unwrap();
    let mut g = Game::new(seed, 0).unwrap();
    g.state.current_player = Some(1);
    g.state.card_table = CardTable::new([
        vec![tax(), CardId::StoneTrader],
        vec![
            CardId::GoldenHands,
            CardId::Stonecutter,
            CardId::Bricklayer,
            CardId::Ceramics,
            CardId::WellBuilder,
        ],
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![],
    ])
    .unwrap();
    g.state.players[0].inventory = goods(&[(Good::Food, food), (Good::Clay, 2), (Good::Wood, 2)]);
    activate(&mut g, 0, tax());
    g.state.players[0].inventory = goods(&[(Good::Food, food)]);
    g.state.players[1].inventory = goods(&[(Good::Clay, 5), (Good::Stone, 3)]);
    g
}
fn begin_card(g: &mut Game, player: usize, card: CardId, cost: CostChoice) {
    apply(
        g,
        Command::Place {
            player,
            worker: 0,
            space: "major_or_minor".into(),
        },
    );
    let command = Command::ChooseCard { player, card, cost };
    until(g, |g| g.legal_actions().contains(&command));
    apply(g, command);
}
fn begin_major(g: &mut Game, card: CardId, cost: CostChoice) {
    begin_card(g, 1, card, cost);
    until(g, |g| {
        g.timing_observation()
            .is_some_and(|t| t.player == 0 && t.choices.iter().any(|c| c.source_card == tax()))
    });
}

#[test]
fn g_tax_collector_reductions_use_actual_payment_and_single_paid_unit_has_no_second() {
    let mut g = fixture(2);
    activate(&mut g, 1, CardId::Stonecutter);
    activate(&mut g, 1, CardId::Bricklayer);
    begin_major(&mut g, CardId::Fireplace2, CostChoice::Resources);
    assert_eq!(
        g.timing_observation().unwrap().choices[0].effect,
        rule_actions::TimingEffect::ChooseReceive {
            options: vec![goods(&[(Good::Clay, 1)])]
        }
    );
    let play = g
        .state
        .trace
        .iter()
        .find_map(|e| {
            e.card
                .as_ref()
                .filter(|c| e.stage == Stage::CardBody && c.card == CardId::Fireplace2)
        })
        .unwrap();
    assert_eq!(play.payment, goods(&[(Good::Clay, 1)]));
    choose(&mut g, Good::Clay, false);
    finish(&mut g);
    assert_eq!(
        g.state.players[0].inventory,
        goods(&[(Good::Food, 2), (Good::Clay, 1)])
    );
}

#[test]
fn g_tax_collector_substitution_uses_paid_goods_and_stone_is_not_an_action_take() {
    let mut g = fixture(0);
    activate(&mut g, 0, CardId::StoneTrader);
    g.state.players[1].inventory.insert(Good::Food, 1);
    activate(&mut g, 1, CardId::GoldenHands);
    g.state.players[1].inventory.remove(&Good::Food);
    g.state.players[1].inventory.insert(Good::Wood, 1);
    let cost = CostChoice::ResourceSubstitution {
        source: CardId::GoldenHands,
        from: Good::Clay,
        to: Good::Wood,
        base: Box::new(CostChoice::Resources),
    };
    begin_major(&mut g, CardId::ClayOven, cost);
    assert_eq!(
        g.timing_observation().unwrap().choices[0].effect,
        rule_actions::TimingEffect::ChooseReceive {
            options: vec![
                goods(&[(Good::Wood, 1)]),
                goods(&[(Good::Clay, 1)]),
                goods(&[(Good::Stone, 1)]),
            ],
        }
    );
    choose(&mut g, Good::Stone, false);
    for _ in 0..160 {
        assert!(g.timing_observation().is_none_or(|timing| {
            timing
                .choices
                .iter()
                .all(|choice| choice.source_card != CardId::StoneTrader)
        }));
        if g.state.pending.is_none() && g.state.lifecycle.is_empty() {
            assert_eq!(g.state.players[0].inventory, goods(&[(Good::Stone, 1)]));
            return;
        }
        let command = g.recommend().unwrap();
        apply(&mut g, command);
    }
    panic!("bounded substituted major purchase");
}

#[test]
fn g_tax_collector_free_return_and_own_major_play_do_not_trigger() {
    for case in 0..3 {
        let mut g = fixture(2);
        let (player, card, cost) = match case {
            0 => {
                activate(&mut g, 1, CardId::ClayOven);
                activate(&mut g, 1, CardId::Ceramics);
                (1, CardId::Pottery, CostChoice::Resources)
            }
            1 => {
                activate(&mut g, 1, CardId::Fireplace2);
                (
                    1,
                    CardId::CookingHearth4,
                    CostChoice::ReturnImprovement {
                        card: CardId::Fireplace2,
                    },
                )
            }
            _ => {
                g.state.current_player = Some(0);
                g.state.players[0].inventory = goods(&[(Good::Clay, 2), (Good::Food, 2)]);
                (0, CardId::Fireplace2, CostChoice::Resources)
            }
        };
        begin_card(&mut g, player, card, cost);
        finish(&mut g);
        assert!(!g.state.lifecycle_trace.iter().any(|e| matches!(&e.result, Some(rounds::LifecycleResult::AbilityReceipt { source,.. }) if source.card() == tax())));
    }
}

#[test]
fn g_tax_collector_unfunded_second_is_optional_and_first_is_mandatory() {
    let mut g = fixture(0);
    begin_major(&mut g, CardId::ClayOven, CostChoice::Resources);
    let before = g.clone();
    assert!(
        g.apply("skip-mandatory-tax", Command::FinishTiming { player: 0 })
            .is_err()
    );
    assert_eq!(g, before);
    choose(&mut g, Good::Clay, false);
    finish(&mut g);
    assert_eq!(g.state.players[0].inventory, goods(&[(Good::Clay, 1)]));
}

fn owner_turn(g: &mut Game, player: usize, round: u8) {
    for _ in 0..220 {
        assert!(g.state.round <= round, "requested round was passed");
        if g.state.round == round
            && g.state.current_player == Some(player)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
        {
            return;
        }
        let command = g.legal_actions().into_iter().find(|c| matches!(c, Command::Place { space, .. }
            if ["forest", "clay_pit", "reed_bank", "fishing", "grain_seeds", "day_laborer", "p5_wood_4", "p5_clay_3", "p5_reed_stone_wood"].contains(&space.as_str())))
            .unwrap_or_else(|| g.recommend().unwrap());
        apply(g, command);
    }
    panic!("bounded owner turn");
}

#[test]
fn g_tax_collector_normal_eg_deal_save_retry_foreign_undo_barrier_and_public_record() {
    let decks = vec![cards::Deck::E, cards::Deck::G];
    let seed = (0..2000)
        .find(|&seed| {
            shuffled_round_order(seed)[0] == "major_or_minor"
                && setup::deal_cards_from_pool(seed, &decks, None)
                    .unwrap()
                    .hands[0]
                    .contains(&tax())
        })
        .unwrap();
    let mut g = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut g,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let play = Command::ChooseCard {
        player: 0,
        card: tax(),
        cost: CostChoice::Resources,
    };
    until(&mut g, |g| g.legal_actions().contains(&play));
    apply(&mut g, play);
    finish(&mut g);
    owner_turn(&mut g, 1, 1);
    apply(
        &mut g,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_clay_3".into(),
        },
    );
    finish(&mut g);
    owner_turn(&mut g, 1, 2);
    let clay_before = g.state.players[0]
        .inventory
        .get(&Good::Clay)
        .copied()
        .unwrap_or(0);
    begin_major(&mut g, CardId::Fireplace2, CostChoice::Resources);
    let timing = g.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == tax())
        .unwrap();
    let command = Command::ChooseEffectOption {
        player: 0,
        key: choice.key,
        option: rule_actions::EffectOption::Receive {
            goods: goods(&[(Good::Clay, 1)]),
        },
    };
    let accepted = g.apply("normal-tax-first", command.clone()).unwrap();
    let once = g.clone();
    assert_eq!(g.apply("normal-tax-first", command).unwrap(), accepted);
    assert_eq!(g, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&g).unwrap()).unwrap();
    for game in [&mut g, &mut restored] {
        until(game, |g| {
            g.timing_observation().is_some_and(|t| {
                t.choices.iter().any(|c| {
                    matches!(
                        c.effect,
                        rule_actions::TimingEffect::ChoosePayThenReceive { .. }
                    )
                })
            })
        });
        choose(game, Good::Clay, true);
        finish(game);
    }
    assert_eq!(g, restored);
    assert_eq!(
        g.state.players[0].inventory.get(&Good::Clay),
        Some(&(clay_before + 2))
    );
    let before = g.clone();
    assert!(
        g.apply("undo-other-tax-choice", Command::Undo { player: 1 })
            .is_err()
    );
    assert_eq!(g, before);
    g.validate().unwrap();
    assert_eq!(g.record().replay().unwrap().game().state, g.state);
}
fn choose(g: &mut Game, good: Good, paid: bool) {
    let timing = g.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == tax())
        .unwrap();
    apply(
        g,
        Command::ChooseEffectOption {
            player: timing.player,
            key: choice.key,
            option: if paid {
                rule_actions::EffectOption::PayThenReceive {
                    cost: goods(&[(Good::Food, 1)]),
                    goods: goods(&[(good, 1)]),
                }
            } else {
                rule_actions::EffectOption::Receive {
                    goods: goods(&[(good, 1)]),
                }
            },
        },
    );
}

#[test]
fn g_tax_collector_borrower_claim_is_independent_of_physical_owner() {
    let mut g = fixture(0);
    activate(&mut g, 2, CardId::JackOfAllTrades);
    g.state.players[2].inventory = goods(&[(Good::Food, 3)]);
    apply(
        &mut g,
        Command::Place {
            player: 1,
            worker: 0,
            space: "major_or_minor".into(),
        },
    );
    until(&mut g, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing.player == 2
                && timing.operation.target == "action-use"
                && timing.boundary == Boundary::Before
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let key = g
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut g,
        Command::ChooseEffectOption {
            player: 2,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 0,
                card: tax(),
            },
        },
    );
    until(&mut g, |g| g.state.card_table.occupation_lease().is_some());
    let lease = g.state.card_table.occupation_lease().unwrap();
    assert_eq!(lease.source.copied.owner, 0);
    assert_eq!(lease.source.copied.card, tax());
    assert_eq!(g.state.players[2].inventory.get(&Good::Food), Some(&2));
    let buy = Command::ChooseCard {
        player: 1,
        card: CardId::ClayOven,
        cost: CostChoice::Resources,
    };
    until(&mut g, |g| g.legal_actions().contains(&buy));
    apply(&mut g, buy);
    until(&mut g, |g| {
        g.timing_observation()
            .is_some_and(|t| t.player == 0 && t.choices.iter().any(|c| c.source_card == tax()))
    });
    choose(&mut g, Good::Stone, false);
    until(&mut g, |g| {
        g.timing_observation()
            .is_some_and(|t| t.player == 2 && t.choices.iter().any(|c| c.source_card == tax()))
    });
    assert_eq!(
        g.timing_observation().unwrap().choices[0].effect,
        rule_actions::TimingEffect::ChooseReceive {
            options: vec![goods(&[(Good::Clay, 1)]), goods(&[(Good::Stone, 1)])]
        }
    );
    choose(&mut g, Good::Stone, false);
    until(&mut g, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices.iter().any(|c| {
                matches!(
                    c.effect,
                    rule_actions::TimingEffect::ChoosePayThenReceive { .. }
                )
            })
        })
    });
    choose(&mut g, Good::Clay, true);
    finish(&mut g);
    assert_eq!(g.state.players[0].inventory, goods(&[(Good::Stone, 1)]));
    assert_eq!(
        g.state.players[2].inventory,
        goods(&[(Good::Food, 1), (Good::Clay, 1), (Good::Stone, 1)])
    );
}

#[test]
fn g_tax_collector_second_payment_rechecks_live_source_and_food_atomically() {
    let mut g = fixture(1);
    begin_major(&mut g, CardId::ClayOven, CostChoice::Resources);
    choose(&mut g, Good::Clay, false);
    until(&mut g, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices.iter().any(|c| {
                matches!(
                    c.effect,
                    rule_actions::TimingEffect::ChoosePayThenReceive { .. }
                )
            })
        })
    });
    choose(&mut g, Good::Stone, true);
    until(&mut g, |g| {
        g.state
            .lifecycle
            .front()
            .is_some_and(|s| matches!(s.effect, rounds::LifecycleEffect::PayAbility { .. }))
    });
    for fault in 0..2 {
        let mut stale = g.clone();
        if fault == 0 {
            let activation = stale.state.card_table.activation(tax()).unwrap().event_id;
            let cause = stale.allocate_id().unwrap();
            stale
                .state
                .card_table
                .deactivate_occupation(0, tax(), activation, cause)
                .unwrap();
        } else {
            stale.state.players[0].inventory.remove(&Good::Food);
        }
        let before = stale.clone();
        assert!(stale.apply("stale-tax-payment", Command::Advance).is_err());
        assert_eq!(stale, before);
    }
}
#[test]
fn g_tax_collector_receives_then_optionally_buys_remaining_actual_material() {
    let mut g = fixture(1);
    begin_major(&mut g, CardId::ClayOven, CostChoice::Resources);
    let first = g.timing_observation().unwrap();
    assert_eq!(first.choices.len(), 1);
    assert_eq!(
        first.choices[0].effect,
        rule_actions::TimingEffect::ChooseReceive {
            options: vec![goods(&[(Good::Clay, 1)]), goods(&[(Good::Stone, 1)])]
        }
    );
    assert_eq!(
        g.state.players[1].inventory,
        goods(&[(Good::Clay, 2), (Good::Stone, 2)])
    );
    choose(&mut g, Good::Stone, false);
    until(&mut g, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices.iter().any(|c| {
                matches!(
                    c.effect,
                    rule_actions::TimingEffect::ChoosePayThenReceive { .. }
                )
            })
        })
    });
    let second = g.timing_observation().unwrap();
    assert_eq!(
        second.choices[0].effect,
        rule_actions::TimingEffect::ChoosePayThenReceive {
            cost: goods(&[(Good::Food, 1)]),
            options: vec![goods(&[(Good::Clay, 1)])]
        }
    );
    let invalid = Command::ChooseEffectOption {
        player: 0,
        key: second.choices[0].key,
        option: rule_actions::EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 1)]),
            goods: goods(&[(Good::Stone, 1)]),
        },
    };
    let before = g.clone();
    assert!(g.apply("duplicate-sole-stone", invalid).is_err());
    assert_eq!(g, before);
    choose(&mut g, Good::Clay, true);
    finish(&mut g);
    assert_eq!(
        g.state.players[0].inventory,
        goods(&[(Good::Stone, 1), (Good::Clay, 1)])
    );
    assert_eq!(
        g.state.players[1].inventory,
        goods(&[(Good::Clay, 2), (Good::Stone, 2)])
    );
}

#[test]
fn g_tax_collector_paid_major_in_minor_slot_keeps_major_identity() {
    let mut g = fixture(1);
    activate(&mut g, 1, CardId::WellBuilder);
    g.state.players[1].inventory.insert(Good::Wood, 1);
    apply(
        &mut g,
        Command::Place {
            player: 1,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let command = Command::ChooseCard {
        player: 1,
        card: CardId::Well,
        cost: CostChoice::Resources,
    };
    until(&mut g, |g| g.legal_actions().contains(&command));
    apply(&mut g, command);
    until(&mut g, |g| {
        g.timing_observation().is_some_and(|t| t.player == 0)
    });
    assert_eq!(
        g.timing_observation().unwrap().choices[0].effect,
        rule_actions::TimingEffect::ChooseReceive {
            options: vec![goods(&[(Good::Wood, 1)]), goods(&[(Good::Stone, 1)])]
        }
    );
    choose(&mut g, Good::Wood, false);
    until(&mut g, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices.iter().any(|c| {
                matches!(
                    c.effect,
                    rule_actions::TimingEffect::ChoosePayThenReceive { .. }
                )
            })
        })
    });
    choose(&mut g, Good::Stone, true);
    finish(&mut g);
    assert_eq!(
        g.state.players[0].inventory,
        goods(&[(Good::Wood, 1), (Good::Stone, 1)])
    );
}
