use super::*;

#[test]
fn g_auctioneer_printed_contract_and_future_lots() {
    let id = CardId::try_from(108008).unwrap();
    let card = cards::card(id).expect("classic G Auctioneer is executable");
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(cards::on_play(id, 1).unwrap().len(), 4);
    assert_eq!(cards::on_play(id, 9).unwrap().len(), 2);
    assert!(cards::on_play(id, 14).unwrap().is_empty());
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-auction-{}", game.ledger.len()), command)
        .unwrap();
}

fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..150 {
        if condition(game) {
            return;
        }
        apply(game, game.recommend().expect("auction has a continuation"));
    }
    panic!("auction fixture did not reach its boundary");
}

pub(crate) fn fixture(start: usize) -> Game {
    fixture_with_cards(start, 7, &[])
}

fn fixture_with_cards(start: usize, round: u8, extras: &[(usize, CardId)]) -> Game {
    let mut game = Game::new(7, start).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0].push(CardId::Auctioneer);
    for &(player, card) in extras {
        hands[player].push(card);
    }
    game.state.card_table = CardTable::new(hands).unwrap();
    let plan = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Auctioneer,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(plan, event).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 8)]);
    }
    for &(player, card) in extras {
        let plan = game
            .state
            .card_table
            .prepare_play(
                player,
                card,
                &game.state.players[player].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(plan, event).unwrap();
        if card == CardId::Bureaucrat {
            let source = game.stored_good_source(player, card).unwrap();
            game.queue_stored_good_deposit(source, 3, None).unwrap();
            apply(
                &mut game,
                Command::UseStoredGood {
                    player,
                    source,
                    action: stored_goods::StoredGoodAction::Deposit { amount: 2 },
                },
            );
            until(&mut game, |g| {
                g.stored_good_remaining(source, Good::Food) == 2
            });
        }
    }
    game.state.round = round;
    game.state.phase = Phase::RoundStart;
    game.state.current_player = None;
    let operation = game.operation("round", None).unwrap();
    let event = LifecycleStep::new(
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
    until(&mut game, |g| g.active_auction().is_some());
    game
}

#[test]
fn g_auctioneer_secret_bids_save_retry_and_other_operations_stay_private() {
    let mut game = fixture(0);
    let reference = game.observe(0).unwrap().auction.unwrap().auction;
    let mut other_bid = game.clone();
    let accepted = game
        .apply(
            "secret-first",
            Command::BidAuction {
                player: 0,
                auction: reference,
                food: 4,
            },
        )
        .unwrap();
    assert_eq!(
        game.apply(
            "secret-first",
            Command::BidAuction {
                player: 0,
                auction: reference,
                food: 4
            }
        )
        .unwrap(),
        accepted
    );
    other_bid
        .apply(
            "secret-first",
            Command::BidAuction {
                player: 0,
                auction: reference,
                food: 1,
            },
        )
        .unwrap();
    assert_eq!(game.observe(2).unwrap(), other_bid.observe(2).unwrap());
    assert_eq!(
        game.observe_state_only(2).unwrap(),
        other_bid.observe_state_only(2).unwrap()
    );
    assert_eq!(game.observe(0).unwrap().auction.unwrap().own_bid, Some(4));
    assert_eq!(game.observe(2).unwrap().auction.unwrap().own_bid, None);
    assert!(
        game.record()
            .commands
            .iter()
            .all(|d| !matches!(d.command, RecordDecision::BidAuction { .. }))
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], 8);
    let before = game.clone();
    assert!(
        game.apply(
            "wrong-bidder",
            Command::BidAuction {
                player: 2,
                auction: reference,
                food: 2
            }
        )
        .is_err()
    );
    assert!(
        game.apply(
            "expensive-bid",
            Command::BidAuction {
                player: 1,
                auction: reference,
                food: 9
            }
        )
        .is_err()
    );
    assert!(
        game.apply(
            "during-bid",
            Command::ConvertRaw {
                player: 1,
                good: Good::Grain,
                amount: 1
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for player in 1..PLAYER_COUNT {
        let command = Command::BidAuction {
            player,
            auction: reference,
            food: if player == 2 { 5 } else { 0 },
        };
        apply(&mut game, command.clone());
        apply(&mut restored, command);
    }
    assert_eq!(game.legal_actions(), vec![Command::Advance]);
    assert!(
        game.record()
            .commands
            .iter()
            .all(|d| !matches!(d.command, RecordDecision::BidAuction { .. }))
    );
    let before_reveal = game.clone();
    assert!(
        game.apply(
            "pending-reveal-convert",
            Command::ConvertRaw {
                player: 4,
                good: Good::Grain,
                amount: 1
            }
        )
        .is_err()
    );
    assert_eq!(game, before_reveal);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 13);
    assert_eq!(game.state.players[2].inventory[&Good::Food], 3);
    assert_eq!(game.state.players[2].inventory[&Good::Reed], 2);
    assert_eq!(
        game.record()
            .commands
            .iter()
            .filter(|d| matches!(d.command, RecordDecision::BidAuction { .. }))
            .count(),
        5
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|e| e.boundary.is_none()
                && matches!(e.result, Some(LifecycleResult::Auction { .. })))
            .count(),
        1
    );
    assert_eq!(
        game.state
            .card_table
            .reservations()
            .find(|r| r.id == reference.reservation_id)
            .unwrap()
            .status,
        card_table::ReservationStatus::Completed
    );
    assert!(game.undo.is_none());
    let unchanged = game.clone();
    assert!(
        game.apply("revealed-auction-undo", Command::Undo { player: 4 })
            .is_err()
    );
    assert_eq!(game, unchanged);
}

#[test]
fn g_auctioneer_public_bid_resolves_semantic_lot_and_rejects_stale_records() {
    let mut game = fixture(0);
    let reference = game.observe(0).unwrap().auction.unwrap().auction;
    for player in 0..PLAYER_COUNT {
        let command = Command::BidAuction {
            player,
            auction: reference,
            food: if player == 2 { 3 } else { 0 },
        };
        let decision = game.record_decision(&command).unwrap().unwrap();
        let wire = serde_json::to_value(&decision).unwrap();
        assert!(wire.get("reservation_id").is_none());
        let restored: RecordDecision = serde_json::from_value(wire).unwrap();
        assert_eq!(restored.resolve(&game).unwrap(), command);
        let mut wrong = restored.clone();
        let RecordDecision::BidAuction { target_round, .. } = &mut wrong else {
            panic!("bid record");
        };
        *target_round = 9;
        assert!(wrong.resolve(&game).is_err());
        let command = restored.resolve(&game).unwrap();
        apply(&mut game, command);
    }
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(matches!(
        game.state
            .lifecycle_trace
            .iter()
            .find_map(|e| if e.boundary.is_none() {
                e.result
                    .as_ref()
                    .filter(|r| matches!(r, LifecycleResult::Auction { .. }))
            } else {
                None
            }),
        Some(LifecycleResult::Auction { winner: 2, .. })
    ));
}

#[test]
fn g_auctioneer_zero_bid_tie_and_owner_payment_use_round_start_order() {
    for (start, bids, winner, food) in [(3, [0; PLAYER_COUNT], 3, 8), (2, [4, 0, 0, 0, 0], 0, 4)] {
        let mut game = fixture(start);
        let reference = game.observe(start).unwrap().auction.unwrap().auction;
        for offset in 0..PLAYER_COUNT {
            let player = (start + offset) % PLAYER_COUNT;
            apply(
                &mut game,
                Command::BidAuction {
                    player,
                    auction: reference,
                    food: bids[player],
                },
            );
        }
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[winner].inventory[&Good::Reed], 2);
        assert_eq!(game.state.players[winner].inventory[&Good::Food], food);
        if winner != 0 {
            assert_eq!(game.state.players[0].inventory[&Good::Food], 8);
        }
    }
}

#[test]
fn g_auctioneer_normal_eg_deal_play_save_retry_undo_and_public_record() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[cards::Deck::E, cards::Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Auctioneer)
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
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::Auctioneer,
                    ..
                }
            )
        })
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Auctioneer,
        cost: CostChoice::Resources,
    };
    let receipt = game.apply("normal-auctioneer", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-auctioneer", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("normal-auctioneer", command).unwrap(),
        receipt
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    let lots: Vec<_> = game
        .state
        .card_table
        .reservations()
        .map(|r| (r.round, r.goods.clone(), r.resolution.clone()))
        .collect();
    assert_eq!(
        lots,
        [
            (
                7,
                goods(&[(Good::Reed, 2)]),
                cards::ReservationResolution::Auction
            ),
            (
                9,
                goods(&[(Good::Wood, 3)]),
                cards::ReservationResolution::Auction
            ),
            (
                11,
                goods(&[(Good::Clay, 3)]),
                cards::ReservationResolution::Auction
            ),
            (
                13,
                goods(&[(Good::Stone, 2)]),
                cards::ReservationResolution::Auction
            )
        ]
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert!(game.state.card_table.reservations().next().is_none());
}

#[test]
fn g_auctioneer_hides_other_cards_choices_while_bids_are_secret() {
    let mut game = fixture_with_cards(0, 7, &[(1, CardId::Bureaucrat), (2, CardId::Seeress)]);
    assert!(game.stored_good_choices(1).iter().any(|command| matches!(
        command,
        Command::UseStoredGood {
            action: stored_goods::StoredGoodAction::Withdraw { .. },
            ..
        }
    )));
    assert!(
        game.private_round_choices(2)
            .iter()
            .any(|command| matches!(command, Command::InspectFutureRounds { .. }))
    );

    let reference = game.observe(0).unwrap().auction.unwrap().auction;
    for bidder in 0..PLAYER_COUNT {
        for viewer in 0..PLAYER_COUNT {
            let actions = game.legal_actions_for(viewer).unwrap();
            if viewer == bidder {
                assert!(!actions.is_empty());
                for command in actions {
                    assert!(
                        matches!(command, Command::BidAuction { player, .. } if player == bidder)
                    );
                    game.clone().apply("choice-probe", command).unwrap();
                }
            } else {
                assert!(
                    actions.is_empty(),
                    "unexpected choices for player {viewer}: {actions:?}"
                );
            }
        }
        apply(
            &mut game,
            Command::BidAuction {
                player: bidder,
                auction: reference,
                food: 0,
            },
        );
    }
    for viewer in 0..PLAYER_COUNT {
        assert_eq!(
            game.legal_actions_for(viewer).unwrap(),
            vec![Command::Advance]
        );
    }
}

#[test]
fn g_auctioneer_wood_lot_triggers_winners_resource_seller() {
    let mut game = fixture_with_cards(0, 9, &[(1, CardId::ResourceSeller)]);
    let reference = game.observe(0).unwrap().auction.unwrap().auction;
    for player in 0..PLAYER_COUNT {
        apply(
            &mut game,
            Command::BidAuction {
                player,
                auction: reference,
                food: if player == 1 { 3 } else { 0 },
            },
        );
    }
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::ResourceSeller)
        })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::ResourceSeller)
        .unwrap();
    assert_eq!(timing.player, 1);
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&3));
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key: choice.key,
            option: rule_actions::EffectOption::Receive {
                goods: goods(&[(Good::Wood, 1)]),
            },
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&4));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&5));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&11));
}
