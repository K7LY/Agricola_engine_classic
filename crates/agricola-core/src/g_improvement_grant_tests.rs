use super::*;

fn id(raw: u32) -> CardId {
    CardId::try_from(raw).unwrap()
}

#[test]
fn g_improvement_grants_register_three_source_backed_occupations() {
    for (raw, minimum) in [(108032, 3), (108048, 4), (108052, 4)] {
        let definition =
            cards::card(id(raw)).expect("source-backed improvement grant must execute");
        assert_eq!(definition.kind, cards::CardKind::Occupation);
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(cards::metadata(id(raw)).min_players, Some(minimum));
    }
}

fn activate(game: &mut Game, owner: usize, card: CardId) {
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
fn fixture(starting: usize, hands: [Vec<CardId>; 5], active: &[(usize, CardId)]) -> Game {
    let mut game = Game::new(39, starting).unwrap();
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 10),
            (Good::Wood, 10),
            (Good::Clay, 10),
            (Good::Stone, 10),
            (Good::Reed, 10),
        ]);
    }
    for &(owner, card) in active {
        activate(&mut game, owner, card);
    }
    game
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-improvement-{}", game.ledger.len()), command)
        .unwrap();
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}
fn progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                },
            )
    } else {
        game.legal_actions().into_iter().find(|c|matches!(c,Command::Place{space,..} if !["occupation","p5_occupation_or_family_growth","p5_reed_stone_wood","p5_build_room_or_traveling_players","starting_player"].contains(&space.as_str()))).unwrap_or_else(||game.recommend().unwrap_or(Command::Advance))
    };
    apply(game, command);
}
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if ready(game) {
            return;
        }
        assert!(
            game.state.round <= 2,
            "short integration passed its boundary"
        );
        progress(game);
    }
    panic!("short improvement continuation");
}
fn offer(game: &mut Game, card: CardId) -> abilities::BoundaryKey {
    for _ in 0..100 {
        if let Some(choice) = game
            .timing_observation()
            .and_then(|timing| timing.choices.into_iter().find(|c| c.source_card == card))
        {
            return choice.key;
        }
        assert!(!settled(game), "source offer did not appear: {card:?}");
        progress(game);
    }
    panic!("source offer continuation");
}
fn grant_choice(
    game: &Game,
    key: abilities::BoundaryKey,
    opportunity: cards::ImprovementOpportunity,
) -> Command {
    game.legal_actions().into_iter().find(|command|matches!(command,Command::ChooseEffectOption { key:selected, option:EffectOption::GrantAction {action}, .. } if *selected==key && matches!(action.base_action(),cards::GrantedAction::PlayImprovement { opportunity:selected, .. } if *selected==opportunity))).expect("declared improvement branch available")
}
fn choose_card(game: &mut Game, player: usize, card: CardId) {
    let command = Command::ChooseCard {
        player,
        card,
        cost: CostChoice::Resources,
    };
    until(game, |g| g.legal_actions().contains(&command));
    apply(game, command);
}
fn settle_without_offer(game: &mut Game, forbidden: CardId) {
    for _ in 0..200 {
        assert!(
            game.timing_observation()
                .is_none_or(|t| t.choices.iter().all(|c| c.source_card != forbidden))
        );
        if settled(game) {
            return;
        }
        progress(game);
    }
    panic!("forbidden-offer continuation");
}
#[test]
fn g_hobbyist_selects_one_minor_or_major_and_pays_supply_plus_normal_cost() {
    for (opportunity, played, fee, clay) in [
        (cards::ImprovementOpportunity::Minor, CardId::Spices, 1, 0),
        (
            cards::ImprovementOpportunity::Major { major_food_cost: 0 },
            CardId::Fireplace2,
            2,
            2,
        ),
    ] {
        let mut game = fixture(
            1,
            [
                vec![CardId::Hobbyist, CardId::Spices],
                vec![CardId::Woodcutter],
                vec![],
                vec![],
                vec![],
            ],
            &[(0, CardId::Hobbyist)],
        );
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: "occupation".into(),
            },
        );
        choose_card(&mut game, 1, CardId::Woodcutter);
        let key = offer(&mut game, CardId::Hobbyist);
        let forged = Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::GrantAction {
                action: cards::GrantedAction::PlayImprovement {
                    opportunity,
                    required_printed_resource: None,
                },
            },
        };
        let unchanged = game.clone();
        assert!(game.apply("remove-hobbyist-fee", forged).is_err());
        assert_eq!(game, unchanged);
        let before = game.state.clone();
        let command = grant_choice(&game, key, opportunity);
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let accepted = game.apply("hobbyist-grant", command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(
            game.apply("hobbyist-grant", command.clone()).unwrap(),
            accepted
        );
        assert_eq!(game, once);
        assert_eq!(saved.apply("hobbyist-grant", command).unwrap(), accepted);
        choose_card(&mut game, 0, played);
        choose_card(&mut saved, 0, played);
        until(&mut game, settled);
        until(&mut saved, settled);
        assert_eq!(game, saved);
        assert!(
            game.state
                .card_table
                .active_owned(0)
                .unwrap()
                .contains(&played)
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], 10 - fee);
        assert_eq!(game.state.players[0].inventory[&Good::Clay], 10 - clay);
        assert_eq!(game.state.players[1].inventory[&Good::Food], 10);
        assert!(game.timing_observation().is_none());
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
}
#[test]
fn g_hobbyist_own_occupation_does_not_trigger_and_minor_cannot_select_major() {
    let mut game = fixture(
        0,
        [
            vec![CardId::Hobbyist, CardId::Woodcutter, CardId::Spices],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Hobbyist)],
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    choose_card(&mut game, 0, CardId::Woodcutter);
    settle_without_offer(&mut game, CardId::Hobbyist);
    let restricted = cards::GrantedAction::PlayImprovement {
        opportunity: cards::ImprovementOpportunity::Minor,
        required_printed_resource: None,
    };
    assert!(
        !game
            .granted_card_choices(0, &restricted)
            .iter()
            .any(|c| matches!(
                c,
                Command::ChooseCard {
                    card: CardId::Fireplace2,
                    ..
                }
            ))
    );
}
#[test]
fn g_ringmaster_can_pay_major_fee_with_same_action_conjurer_grain() {
    let mut game = fixture(
        0,
        [
            vec![CardId::Ringmaster, CardId::Conjurer, CardId::Spices],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Ringmaster), (0, CardId::Conjurer)],
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseTravelingPlayers { player: 0 })
    });
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    let key = offer(&mut game, CardId::Ringmaster);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert!(game.legal_actions().iter().all(|c|!matches!(c,Command::ChooseEffectOption { option:EffectOption::GrantAction {action},.. } if matches!(action.base_action(),cards::GrantedAction::PlayImprovement {opportunity:cards::ImprovementOpportunity::Major {..},..}))));
    let conjurer = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|c| c.source_card == CardId::Conjurer)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: conjurer.key,
        },
    );
    until(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Grain) == Some(&1)
            && g.legal_actions().iter().any(
                |c| matches!(c,Command::ChooseEffectOption {key:selected,..} if *selected==key),
            )
    });
    let command = grant_choice(
        &game,
        key,
        cards::ImprovementOpportunity::Major { major_food_cost: 0 },
    );
    apply(&mut game, command);
    choose_card(&mut game, 0, CardId::Fireplace2);
    until(&mut game, settled);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert_eq!(game.state.players[0].inventory[&Good::Clay], 8);
}
#[test]
fn g_ringmaster_room_branch_does_not_grant_an_improvement() {
    let mut game = fixture(
        0,
        [
            vec![CardId::Ringmaster, CardId::Spices],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Ringmaster)],
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    let command = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        decline_hedge_keeper: false,
        plan: crate::farm::FarmPlan::Build {
            rooms: vec![crate::farm::CellId::new(0, 1).unwrap()],
            stables: vec![],
        },
        room_costs: vec![cards::RoomCostChoice::Ordinary],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
    };
    until(&mut game, |g| g.legal_actions().contains(&command));
    apply(&mut game, command);
    settle_without_offer(&mut game, CardId::Ringmaster);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
}
#[test]
fn g_stone_trader_fixed_direct_stone_and_zero_actual_stone_payment_still_qualify() {
    let mut game = fixture(
        0,
        [
            vec![
                CardId::StoneTrader,
                CardId::Stonecutter,
                CardId::HandMill,
                CardId::Spices,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::StoneTrader), (0, CardId::Stonecutter)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_reed_stone_wood".into(),
        },
    );
    let key = offer(&mut game, CardId::StoneTrader);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::HandMill,
                    ..
                }
            )
        })
    });
    assert!(game.legal_actions().iter().all(|c| !matches!(
        c,
        Command::ChooseCard {
            card: CardId::Spices | CardId::Fireplace2,
            ..
        }
    )));
    let before = game.clone();
    assert!(
        game.apply(
            "unprinted-stone",
            Command::ChooseCard {
                player: 0,
                card: CardId::Spices,
                cost: CostChoice::Resources
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    choose_card(&mut game, 0, CardId::HandMill);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    assert_eq!(game.state.players[0].inventory[&Good::Stone], 1);
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::HandMill)
    );
}

fn borrowed_stone_trader() -> (Game, occupation_sources::OccupationLease) {
    borrowed_stone_trader_with(&[])
}
fn borrowed_stone_trader_with(extra: &[CardId]) -> (Game, occupation_sources::OccupationLease) {
    let mut game = fixture(
        0,
        [
            [
                vec![CardId::JackOfAllTrades, CardId::HandMill],
                extra.to_vec(),
            ]
            .concat(),
            vec![],
            vec![CardId::StoneTrader],
            vec![],
            vec![],
        ],
        &[(0, CardId::JackOfAllTrades), (2, CardId::StoneTrader)],
    );
    if extra.contains(&CardId::Schoolhouse) {
        activate(&mut game, 0, CardId::Schoolhouse);
    }
    let event_id = game.allocate_id().unwrap();
    let lease = occupation_sources::OccupationLease {
        source: occupation_sources::BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game
                .state
                .card_table
                .physical_rule_source(2, CardId::StoneTrader)
                .unwrap(),
            event_id,
        },
        expiry: occupation_sources::LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 0,
        },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    (game, lease)
}
fn stone_trade_offer(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_reed_stone_wood".into(),
        },
    );
    let key = offer(game, CardId::StoneTrader);
    apply(game, Command::ChooseEffect { player: 0, key });
}
#[test]
fn g_stone_trader_borrowed_grant_pays_borrower_and_fee_rejects_replaced_lease() {
    let (mut game, _) = borrowed_stone_trader();
    let owner = game.state.players[2].inventory.clone();
    stone_trade_offer(&mut game);
    choose_card(&mut game, 0, CardId::HandMill);
    until(&mut game, settled);
    assert_eq!(game.state.players[2].inventory, owner);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Stone));
    let (mut game, lease) = borrowed_stone_trader();
    stone_trade_offer(&mut game);
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(step.effect, rounds::LifecycleEffect::PayAbility { .. })
        })
    });
    let event_id = game.allocate_id().unwrap();
    game.state
        .card_table
        .install_occupation_lease(occupation_sources::OccupationLease {
            source: occupation_sources::BorrowedRuleSource {
                event_id,
                ..lease.source
            },
            expiry: lease.expiry,
        })
        .unwrap();
    let before = game.clone();
    assert!(game.apply("replaced-grant-fee", Command::Advance).is_err());
    assert_eq!(game, before);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
}
#[test]
fn g_stone_trader_card_payment_and_body_revalidate_original_rule_source() {
    for stage in [Stage::CardPaymentBody, Stage::CardBody] {
        let (mut game, lease) = borrowed_stone_trader();
        stone_trade_offer(&mut game);
        choose_card(&mut game, 0, CardId::HandMill);
        until(&mut game, |g| {
            g.state.lifecycle.is_empty()
                && g.state.pending.as_ref().is_some_and(|p| p.stage == stage)
        });
        let event_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .install_occupation_lease(occupation_sources::OccupationLease {
                source: occupation_sources::BorrowedRuleSource {
                    event_id,
                    ..lease.source
                },
                expiry: lease.expiry,
            })
            .unwrap();
        let before = game.clone();
        assert!(game.apply("replaced-grant-card", Command::Advance).is_err());
        assert_eq!(game, before);
        assert!(
            !game
                .state
                .card_table
                .active_owned(0)
                .unwrap()
                .contains(&CardId::HandMill)
        );
    }
}
#[test]
fn g_improvement_grants_normal_g_deals_actual_trigger_save_retry_undo_public_record() {
    for source in [CardId::Hobbyist, CardId::Ringmaster, CardId::StoneTrader] {
        let target = if source == CardId::StoneTrader {
            id(108102)
        } else {
            id(108093)
        };
        let seed = (0..2000)
            .find(|&seed| {
                let deal = setup::deal_cards_from_pool(seed, &[Deck::G], None).unwrap();
                deal.hands[0].contains(&source) && deal.hands[0].contains(&target)
            })
            .unwrap();
        let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        choose_card(&mut game, 0, source);
        let undo_before;
        if source == CardId::Hobbyist {
            until(&mut game, |g| {
                settled(g) && g.state.current_player == Some(1)
            });
            let occupation = game
                .state
                .card_table
                .hand(1)
                .unwrap()
                .iter()
                .copied()
                .find(|&card| cards::metadata(card).kind == cards::CardKind::Occupation)
                .unwrap();
            apply(
                &mut game,
                Command::Place {
                    player: 1,
                    worker: 0,
                    space: "p5_occupation_or_family_growth".into(),
                },
            );
            choose_card(&mut game, 1, occupation);
            let key = offer(&mut game, source);
            undo_before = game.state.clone();
            let command = grant_choice(&game, key, cards::ImprovementOpportunity::Minor);
            normal_grant_commit(&mut game, command, target);
        } else if source == CardId::Ringmaster {
            until(&mut game, |g| {
                settled(g) && g.state.current_player == Some(0)
            });
            undo_before = game.state.clone();
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 1,
                    space: "p5_build_room_or_traveling_players".into(),
                },
            );
            until(&mut game, |g| {
                g.legal_actions()
                    .contains(&Command::ChooseTravelingPlayers { player: 0 })
            });
            apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
            let key = offer(&mut game, source);
            let command = grant_choice(&game, key, cards::ImprovementOpportunity::Minor);
            normal_grant_commit(&mut game, command, target);
        } else {
            until(&mut game, |g| {
                settled(g) && g.state.current_player == Some(0)
            });
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 1,
                    space: "p5_reed_stone_wood".into(),
                },
            );
            until(&mut game, |g| {
                settled(g) && g.state.round == 2 && g.state.current_player == Some(0)
            });
            undo_before = game.state.clone();
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "p5_reed_stone_wood".into(),
                },
            );
            let key = offer(&mut game, source);
            normal_grant_commit(&mut game, Command::ChooseEffect { player: 0, key }, target);
        }
        assert!(game.state.trace.iter().any(|entry| {
            entry
                .card
                .as_ref()
                .is_some_and(|fact| fact.card == target && fact.result.is_some())
        }));
        game.validate().unwrap();
        let record = game.record();
        assert!(
            !serde_json::to_string(&record)
                .unwrap()
                .contains("activation_event_id")
        );
        assert_eq!(record.replay().unwrap().game().state, game.state);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, undo_before);
    }
}
fn normal_grant_commit(game: &mut Game, command: Command, target: CardId) {
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&*game).unwrap()).unwrap();
    let accepted = game
        .apply("normal-improvement-grant", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-improvement-grant", command.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(*game, once);
    assert_eq!(
        saved.apply("normal-improvement-grant", command).unwrap(),
        accepted
    );
    choose_card(game, 0, target);
    choose_card(&mut saved, 0, target);
    until(game, settled);
    until(&mut saved, settled);
    assert_eq!(*game, saved);
}

#[test]
fn g_stone_trader_card_scheduled_stone_receipt_is_not_a_direct_action_take() {
    let mut game = fixture(
        0,
        [
            vec![CardId::StoneTrader, CardId::Stonecutter, CardId::StoneCart],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::StoneTrader), (0, CardId::Stonecutter)],
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    choose_card(&mut game, 0, CardId::StoneCart);
    for _ in 0..300 {
        assert!(game.timing_observation().is_none_or(|t| {
            t.choices
                .iter()
                .all(|c| c.source_card != CardId::StoneTrader)
        }));
        if game.state.round == 2 && settled(&game) && game.state.current_player == Some(0) {
            assert_eq!(game.state.players[0].inventory[&Good::Stone], 11);
            return;
        }
        assert!(game.state.round <= 2);
        progress(&mut game);
    }
    panic!("short scheduled Stone receipt did not settle");
}

#[test]
fn g_hobbyist_other_players_cannot_infer_private_improvement_options() {
    fn at_offer(hidden: CardId) -> Game {
        let mut game = fixture(
            1,
            [
                vec![CardId::Hobbyist, hidden],
                vec![CardId::Woodcutter],
                vec![],
                vec![],
                vec![],
            ],
            &[(0, CardId::Hobbyist)],
        );
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: "occupation".into(),
            },
        );
        choose_card(&mut game, 1, CardId::Woodcutter);
        let _ = offer(&mut game, CardId::Hobbyist);
        game
    }

    let with_minor = at_offer(CardId::Spices);
    let without_minor = at_offer(CardId::ClayMixer);
    let minor = |game: &Game| {
        game.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseEffectOption {
                player: 0,
                option: EffectOption::GrantAction { action }, ..
            } if matches!(action.base_action(), cards::GrantedAction::PlayImprovement {
                opportunity: cards::ImprovementOpportunity::Minor, ..
            }))
        })
    };
    assert!(minor(&with_minor));
    assert!(!minor(&without_minor));
    for viewer in 1..PLAYER_COUNT {
        assert_eq!(
            with_minor.observe(viewer).unwrap(),
            without_minor.observe(viewer).unwrap(),
            "viewer {viewer} must not learn whether the Hobbyist can choose a minor"
        );
    }
}

#[test]
fn g_borrowed_stone_trader_schoolhouse_completes_after_jack_is_discarded() {
    let (mut game, lease) = borrowed_stone_trader_with(&[CardId::Schoolhouse, CardId::Woodcutter]);
    game.state.players[0].inventory.insert(Good::Food, 10);
    stone_trade_offer(&mut game);
    until(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::UseSchoolhouse { player: 0 })
    });
    apply(&mut game, Command::UseSchoolhouse { player: 0 });
    choose_card(&mut game, 0, CardId::Woodcutter);
    assert_eq!(
        game.state
            .card_table
            .occupation_lease()
            .map(|lease| lease.source),
        Some(lease.source)
    );
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    assert!(
        !game
            .state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    assert!(
        game.state
            .card_table
            .activation(CardId::JackOfAllTrades)
            .is_none()
    );
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .active_owned(2)
            .unwrap()
            .contains(&CardId::StoneTrader)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&8));
    assert!(game.state.trace.iter().any(|entry| {
        entry.stage == Stage::CardBody
            && entry.card.as_ref().is_some_and(|fact| {
                fact.card == CardId::Woodcutter && fact.school_replacement.is_some()
            })
    }));
}

#[test]
fn g_stone_trader_other_players_cannot_infer_eligible_private_improvement() {
    fn setup(hidden: CardId) -> Game {
        let mut game = fixture(
            0,
            [
                vec![CardId::StoneTrader, hidden],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            &[(0, CardId::StoneTrader)],
        );
        game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "p5_reed_stone_wood".into(),
            },
        );
        game
    }

    let mut with_stone_cost = setup(CardId::HandMill);
    let mut without_stone_cost = setup(CardId::Spices);
    for _ in 0..100 {
        if with_stone_cost.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::StoneTrader)
        }) {
            break;
        }
        let command = with_stone_cost
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::Advance))
            .expect("Stone receipt must progress without another player decision");
        assert!(without_stone_cost.legal_actions().contains(&command));
        apply(&mut with_stone_cost, command.clone());
        apply(&mut without_stone_cost, command);
    }
    let key = with_stone_cost
        .timing_observation()
        .and_then(|timing| {
            timing
                .choices
                .into_iter()
                .find(|choice| choice.source_card == CardId::StoneTrader)
        })
        .expect("Hand Mill makes Stone Trader's offer usable")
        .key;
    assert!(
        with_stone_cost
            .legal_actions()
            .contains(&Command::ChooseEffect { player: 0, key })
    );
    assert!(!without_stone_cost
        .legal_actions()
        .iter()
        .any(|command| matches!(command, Command::ChooseEffect { player: 0, key: other } if *other == key)));
    assert!(
        without_stone_cost
            .legal_actions()
            .contains(&Command::FinishTiming { player: 0 })
    );
    for viewer in 1..PLAYER_COUNT {
        assert_eq!(
            with_stone_cost.observe(viewer).unwrap(),
            without_stone_cost.observe(viewer).unwrap(),
            "viewer {viewer} must not learn whether Stone Trader has an eligible private improvement"
        );
    }
}
