use super::*;

fn pearl() -> CardId {
    CardId::try_from(108044).unwrap()
}
fn collector() -> CardId {
    CardId::try_from(108047).unwrap()
}

#[test]
fn g_fishing_resource_printed_occupation_contracts() {
    for card in [pearl(), collector()] {
        let definition = cards::card(card).unwrap();
        assert_eq!(definition.kind, cards::CardKind::Occupation);
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(definition.play_disposition, cards::PlayDisposition::Keep);
    }
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("g-fishing-resource-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1500 {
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
    panic!("bounded resource operation did not finish");
}
fn finish(game: &mut Game) {
    until(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
fn collector_fixture(round: u8) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.round = round;
    game.state.card_table =
        CardTable::new([vec![collector()], vec![], vec![], vec![], vec![]]).unwrap();
    game
}
fn play_collector(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c, Command::ChooseCard { card, .. } if *card == collector()))
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card: collector(),
            cost: CostChoice::Resources,
        },
    );
    until(game, |g| g.immediate_card_choice_observation().is_some());
}
fn schedule(game: &mut Game, order: [Good; 4]) {
    apply(
        game,
        Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: collector(),
            option: ImmediateCardOption::ScheduleGoods { order },
        },
    );
}
#[test]
fn g_resource_collector_all_orders_are_distinct_and_no_resource_is_received_on_play() {
    let mut base = collector_fixture(1);
    play_collector(&mut base);
    let choices = base.immediate_card_choice_observation().unwrap().options;
    assert_eq!(choices.len(), 24);
    let mut unique = BTreeSet::new();
    for option in choices {
        let ImmediateCardOption::ScheduleGoods { order } = option else {
            panic!("resource permutation required")
        };
        assert!(unique.insert(order));
        let mut game = base.clone();
        schedule(&mut game, order);
        finish(&mut game);
        let reservations: Vec<_> = game.state.card_table.reservations().collect();
        assert_eq!(reservations.len(), 4);
        for (offset, r) in reservations.iter().enumerate() {
            assert_eq!(r.round, 2 + offset as u8);
            assert_eq!(r.goods, goods(&[(order[offset], 1)]));
            assert_eq!(r.owner, 0);
            assert_eq!(r.source_schedule_ordinal, 1);
            assert_eq!(r.source_played_round, 1);
        }
        assert_eq!(
            game.state.players[0].inventory,
            base.state.players[0].inventory
        );
    }
    for order in [
        [Good::Wood, Good::Wood, Good::Reed, Good::Stone],
        [Good::Food, Good::Clay, Good::Reed, Good::Stone],
    ] {
        let mut invalid = base.clone();
        let before = invalid.clone();
        assert!(
            invalid
                .apply(
                    "bad-order",
                    Command::ChooseImmediateCardEffect {
                        player: 0,
                        source_card: collector(),
                        option: ImmediateCardOption::ScheduleGoods { order }
                    }
                )
                .is_err()
        );
        assert_eq!(invalid, before);
    }
}
#[test]
fn g_resource_collector_future_only_truncates_at_fourteen_and_retries_undo_atomically() {
    for round in [12, 13, 14] {
        let mut game = collector_fixture(round);
        let before = game.state.clone();
        play_collector(&mut game);
        let order = [Good::Stone, Good::Reed, Good::Clay, Good::Wood];
        let command = Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: collector(),
            option: ImmediateCardOption::ScheduleGoods { order },
        };
        let accepted = game.apply("resource-order", command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(game.apply("resource-order", command).unwrap(), accepted);
        assert_eq!(game, once);
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        finish(&mut game);
        finish(&mut saved);
        assert_eq!(saved, game);
        assert_eq!(
            game.state.card_table.reservations().count(),
            (14 - round) as usize
        );
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
}
fn round_start(game: &mut Game, round: u8) {
    game.state.round = round;
    game.state.phase = Phase::RoundStart;
    game.state.current_player = None;
    let operation = game.operation("round", None).unwrap();
    let event = rounds::LifecycleStep::new(
        Phase::RoundStart,
        round,
        &operation,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    )
    .event;
    game.enter_timing(rule_actions::TimingContext::from_lifecycle(&event).unwrap())
        .unwrap();
    until(game, |g| {
        g.state.lifecycle.is_empty() && g.timing_observation().is_none()
    });
}
#[test]
fn g_resource_collector_round_receipt_is_once_and_deactivation_cancels_future() {
    let mut game = collector_fixture(1);
    play_collector(&mut game);
    schedule(&mut game, [Good::Stone, Good::Reed, Good::Clay, Good::Wood]);
    finish(&mut game);
    round_start(&mut game, 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
    round_start(&mut game, 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
    let activation = game
        .state
        .card_table
        .activation(collector())
        .unwrap()
        .event_id;
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, collector(), activation, cause)
        .unwrap();
    round_start(&mut game, 3);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Reed));
    assert_eq!(
        game.state
            .card_table
            .reservations()
            .filter(|r| r.status == card_table::ReservationStatus::Cancelled)
            .count(),
        3
    );
}
fn pearl_fixture(space_food: u32, rod: bool) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hand = vec![pearl()];
    if rod {
        hand.push(CardId::FishingRod);
    }
    game.state.card_table = CardTable::new([hand.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    let inventory = goods(&[(Good::Food, 20), (Good::Wood, 10)]);
    for card in hand {
        let ready = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &inventory,
                CostChoice::Resources,
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, event).unwrap();
    }
    game.state.players[0].inventory.clear();
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, space_food)]);
    game
}
fn purchase(game: &Game) -> Option<rule_actions::TimingChoice> {
    game.timing_observation()?.choices.into_iter().find(|c| {
        c.source_card == pearl()
            && matches!(
                c.effect,
                rule_actions::TimingEffect::BuyActionResource { .. }
            )
    })
}
#[test]
fn g_pearl_seeker_direct_food_bounds_purchase_without_card_bonus_and_receipts_are_separate() {
    let mut game = pearl_fixture(5, true);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    until(&mut game, |g| purchase(g).is_some());
    let choice = purchase(&game).unwrap();
    assert!(matches!(
        choice.effect,
        rule_actions::TimingEffect::BuyActionResource {
            maximum: 2,
            good: Good::Stone,
            ..
        }
    ));
    assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
    assert_eq!(game.state.players[0].inventory[&Good::Stone], 1);
    let invalid = Command::ChooseEffectOption {
        player: 0,
        key: choice.key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 6)]),
            goods: goods(&[(Good::Stone, 3)]),
        },
    };
    let before = game.clone();
    assert!(game.apply("too-many-pearls", invalid).is_err());
    assert_eq!(game, before);
    let command = Command::ChooseEffectOption {
        player: 0,
        key: choice.key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 4)]),
            goods: goods(&[(Good::Stone, 2)]),
        },
    };
    let accepted = game.apply("pearl-buy", command.clone()).unwrap();
    assert_eq!(game.apply("pearl-buy", command).unwrap(), accepted);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(game, saved);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 2), (Good::Stone, 3)])
    );
    assert!(
        game.state
            .trace
            .iter()
            .filter(|t| t.stage == Stage::GoodsTakeBody)
            .all(|t| t.goods.iter().all(|b| !b.goods.contains_key(&Good::Stone)))
    );
    let unchanged = game.clone();
    assert!(
        game.apply(
            "stale-pearl",
            Command::ChooseEffect {
                player: 0,
                key: choice.key
            }
        )
        .is_err()
    );
    assert_eq!(game, unchanged);
}
#[test]
fn g_pearl_seeker_empty_or_single_food_still_grants_free_stone_without_purchase() {
    for food in [0, 1] {
        let mut game = pearl_fixture(food, true);
        let before = game.state.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "fishing".into(),
            },
        );
        finish(&mut game);
        assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food),
            Some(&(food + 1))
        );
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
}
#[test]
fn g_fishing_resource_normal_eg_deals_save_retry_undo_and_public_record() {
    for card in [pearl(), collector()] {
        let seed = (0..1000)
            .find(|&seed| {
                setup::deal_cards_from_pool(seed, &[cards::Deck::E, cards::Deck::G], None)
                    .unwrap()
                    .hands[0]
                    .contains(&card)
            })
            .unwrap();
        let mut game = Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap();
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
            cost: CostChoice::Resources,
        };
        let accepted = game.apply("normal-resource-play", command.clone()).unwrap();
        assert_eq!(
            game.apply("normal-resource-play", command).unwrap(),
            accepted
        );
        if card == collector() {
            until(&mut game, |g| {
                g.immediate_card_choice_observation().is_some()
            });
            schedule(&mut game, [Good::Reed, Good::Wood, Good::Stone, Good::Clay]);
        }
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        finish(&mut game);
        finish(&mut saved);
        assert_eq!(saved, game);
        game.validate().unwrap();
        assert_eq!(game.record().replay().unwrap().game().state, game.state);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
}

#[test]
fn g_pearl_seeker_payment_rechecks_live_source_and_food_before_receipt() {
    let mut game = pearl_fixture(4, false);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    until(&mut game, |g| purchase(g).is_some());
    let key = purchase(&game).unwrap().key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Food, 4)]),
                goods: goods(&[(Good::Stone, 2)]),
            },
        },
    );
    until(&mut game, |g| {
        g.state
            .lifecycle
            .front()
            .is_some_and(|s| matches!(s.effect, rounds::LifecycleEffect::PayAbility { .. }))
    });
    for fault in 0..2 {
        let mut stale = game.clone();
        if fault == 0 {
            let activation = stale.state.card_table.activation(pearl()).unwrap().event_id;
            let cause = stale.allocate_id().unwrap();
            stale
                .state
                .card_table
                .deactivate_occupation(0, pearl(), activation, cause)
                .unwrap();
        } else {
            stale.state.players[0].inventory.clear();
        }
        let before = stale.clone();
        assert!(
            stale
                .apply("stale-pearl-payment", Command::Advance)
                .is_err()
        );
        assert_eq!(stale, before);
    }
}

#[test]
fn g_pearl_seeker_ignores_fisherman_bonus_after_paying_another_players_rod() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![pearl(), CardId::Fisherman],
        vec![CardId::FishingRod],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let stock = goods(&[(Good::Food, 20), (Good::Wood, 10)]);
    for (owner, card) in [
        (0, pearl()),
        (0, CardId::Fisherman),
        (1, CardId::FishingRod),
    ] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &stock,
                CostChoice::Resources,
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory.clear();
    game.state.players[1].inventory.clear();
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, 5)]);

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
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Fisherman)
        })
    });
    let fisherman = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::Fisherman)
        .unwrap();
    assert!(matches!(
        fisherman.effect,
        rule_actions::TimingEffect::DoubleActionFood { food: 5, ref payments }
            if payments.len() == 1
    ));
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: fisherman.key,
        },
    );
    until(&mut game, |game| purchase(game).is_some());
    let choice = purchase(&game).unwrap();
    assert!(matches!(
        choice.effect,
        rule_actions::TimingEffect::BuyActionResource {
            maximum: 2,
            good: Good::Stone,
            ..
        }
    ));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&9));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
    let invalid = Command::ChooseEffectOption {
        player: 0,
        key: choice.key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 6)]),
            goods: goods(&[(Good::Stone, 3)]),
        },
    };
    assert!(!game.legal_actions().contains(&invalid));
    let before = game.clone();
    assert!(
        game.apply("fisherman-bonus-is-not-fishing-food", invalid)
            .is_err()
    );
    assert_eq!(game, before);
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Food, 4)]),
                goods: goods(&[(Good::Stone, 2)]),
            },
        },
    );
    finish(&mut game);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 5), (Good::Stone, 3)])
    );
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 1)]));
}

#[test]
fn g_pearl_seeker_golem_counts_each_fishing_action_separately() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![pearl(), CardId::Golem], vec![], vec![], vec![], vec![]]).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 40),
            (Good::Wood, 40),
            (Good::Clay, 40),
            (Good::Reed, 40),
            (Good::Stone, 40),
        ]);
    }
    for card in [pearl(), CardId::CookingHearth4] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let play_golem = Command::ChooseCard {
        player: 0,
        card: CardId::Golem,
        cost: CostChoice::Resources,
    };
    until(&mut game, |game| game.legal_actions().contains(&play_golem));
    apply(&mut game, play_golem);
    finish(&mut game);
    until(&mut game, |game| {
        game.state.round == 2
            && game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
    let golem = game.stored_good_source(0, CardId::Golem).unwrap();
    assert_eq!(game.stored_good_remaining(golem, Good::Clay), 1);
    game.state.players[0].inventory.clear();
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, 5)]);
    let trace_start = game.state.trace.len();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    until(&mut game, |game| purchase(game).is_some());
    let first_timing = game.timing_observation().unwrap();
    let first_action = first_timing.operation.event_id;
    let first = purchase(&game).unwrap();
    assert!(matches!(
        first.effect,
        rule_actions::TimingEffect::BuyActionResource { maximum: 2, .. }
    ));
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: first.key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Food, 4)]),
                goods: goods(&[(Good::Stone, 2)]),
            },
        },
    );
    until(&mut game, |game| {
        purchase(game).is_some_and(|_| {
            game.timing_observation()
                .is_some_and(|timing| timing.operation.event_id != first_action)
        }) || (game.state.pending.is_none() && game.state.lifecycle.is_empty())
    });
    assert!(
        purchase(&game).is_none(),
        "the second fishing take contains only 1 Food"
    );
    let takes: Vec<_> = game.state.trace[trace_start..]
        .iter()
        .filter(|event| event.stage == Stage::GoodsTakeBody && event.space == "fishing")
        .collect();
    assert_eq!(takes.len(), 2);
    assert_ne!(takes[0].action_cause, takes[1].action_cause);
    assert_eq!(takes[0].goods[0].goods, goods(&[(Good::Food, 5)]));
    assert_eq!(takes[1].goods[0].goods, goods(&[(Good::Food, 1)]));
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 2), (Good::Stone, 4)])
    );
}
