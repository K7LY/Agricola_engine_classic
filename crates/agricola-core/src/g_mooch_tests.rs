use super::*;
fn mooch() -> CardId {
    CardId::try_from(108041).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("mooch-{}", game.ledger.len()), command)
        .unwrap();
}
#[track_caller]
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if ready(game) {
            return;
        }
        let legal = game.legal_actions();
        let command = legal
            .iter()
            .find(|c| {
                matches!(
                    c,
                    Command::FinishTiming { .. }
                        | Command::FinishAction { .. }
                        | Command::FinishBake { .. }
                )
            })
            .cloned()
            .or_else(|| {
                legal
                    .iter()
                    .find(|c| matches!(c, Command::Advance))
                    .cloned()
            })
            .unwrap_or_else(|| game.recommend().expect("bounded fixture decision"));
        apply(game, command);
    }
    panic!(
        "Mooch decision did not settle phase={:?} pending={:?} timing={:?} access={:?} last={:?}",
        game.state.phase,
        game.state.pending,
        game.timing_observation(),
        game.state.mooch_access,
        game.state.lifecycle_trace.last()
    );
}
fn activate(game: &mut Game, owner: usize, card: CardId) {
    let stock = goods(&[
        (Good::Food, 30),
        (Good::Wood, 30),
        (Good::Clay, 30),
        (Good::Reed, 30),
        (Good::Stone, 30),
        (Good::Grain, 30),
        (Good::Vegetable, 30),
    ]);
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let prepared = game
        .state
        .card_table
        .prepare_play(owner, card, &stock, CostChoice::Resources, fee, 1)
        .unwrap();
    let id = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, id).unwrap();
}
fn play_fixture(peer: &[CardId], own: &[CardId]) -> Game {
    let seed = (0..100)
        .find(|&seed| shuffled_round_order(seed)[0] == "sow_and_bake")
        .unwrap();
    let mut game = Game::new(seed, 0).unwrap();
    game.state.card_table = CardTable::new([
        std::iter::once(mooch())
            .chain(own.iter().copied())
            .filter(|&c| cards::metadata(c).kind != cards::CardKind::MajorImprovement)
            .collect(),
        peer.iter()
            .copied()
            .filter(|&c| cards::metadata(c).kind != cards::CardKind::MajorImprovement)
            .collect(),
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for &card in peer {
        activate(&mut game, 1, card);
    }
    for &card in own {
        activate(&mut game, 0, card);
    }
    game.state.players[0].inventory =
        goods(&[(Good::Food, 10), (Good::Grain, 3), (Good::Vegetable, 2)]);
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
            .any(|c| matches!(c,Command::ChooseCard {card,..} if *card == mooch()))
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: mooch(),
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| matches!(c.effect, rule_actions::TimingEffect::ChooseMoochPeer { .. }))
        })
    });
    game
}
fn choose_peer(game: &mut Game) {
    let t = game.timing_observation().unwrap();
    let key = t
        .choices
        .iter()
        .find(|c| matches!(c.effect, rule_actions::TimingEffect::ChooseMoochPeer { .. }))
        .unwrap()
        .key;
    apply(
        game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::MoochPlayer { player: 1 },
        },
    );
    until(game, |g| {
        g.state.lifecycle.is_empty() && g.state.pending.is_none()
    });
    game.state.current_player = Some(0);
}
fn convert(game: &mut Game, card: CardId, recipe_index: usize, units: u32) {
    apply(
        game,
        Command::ConvertCard {
            player: 0,
            card,
            recipe_index,
            units,
        },
    );
    until(game, |g| {
        g.state.lifecycle.is_empty() || g.baking_observation().is_some()
    });
}
#[test]
fn g_mooch_cooks_selected_equipment_with_both_sources_and_preserves_peer_stock() {
    let mut game = play_fixture(&[CardId::Fireplace2], &[]);
    choose_peer(&mut game);
    game.state.players[1].inventory.insert(Good::Vegetable, 1);
    let peer = game.state.players[1].inventory.clone();
    let before_food = game.state.players[0].inventory[&Good::Food];
    convert(&mut game, CardId::Fireplace2, 0, 1);
    assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 1);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before_food + 2
    );
    assert_eq!(game.state.players[1].inventory, peer);
    assert!(game.state.lifecycle_trace.iter().any(|e| e.boundary.is_none() && matches!(e.result,Some(LifecycleResult::CardConversion {source: mooch::ConversionSource::Mooch {equipment,access},..}) if equipment.owner == 1 && access.user() == 0 && access.card() == mooch())));
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 1,
            card: CardId::Fireplace2,
            recipe_index: 0,
            units: 1,
        },
    );
}
#[test]
fn g_mooch_pending_conversion_rejects_revoked_grant_before_debit() {
    let mut game = play_fixture(&[CardId::Fireplace2], &[]);
    choose_peer(&mut game);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index: 0,
            units: 1,
        },
    );
    until(&mut game, |g| {
        g.state
            .lifecycle
            .front()
            .is_some_and(|step| matches!(step.effect, rounds::LifecycleEffect::ConvertCard { .. }))
    });
    let source = game.state.card_table.activation(mooch()).unwrap().event_id;
    let id = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, mooch(), source, id)
        .unwrap();
    let before = game.clone();
    assert!(game.apply("mooch-revoked-body", Command::Advance).is_err());
    assert_eq!(game, before);
}
#[test]
fn g_mooch_excludes_foreign_occupations_but_qualifies_own_meat_seller_with_peer_oven() {
    let mut game = play_fixture(&[CardId::ClayOven, CardId::Turner], &[CardId::MeatSeller]);
    choose_peer(&mut game);
    assert!(game.card_conversion_quote(0, CardId::Turner, 0, 1).is_err());
    game.state.players[0].inventory.insert(Good::Sheep, 1);
    let food = game.state.players[0].inventory[&Good::Food];
    convert(&mut game, CardId::MeatSeller, 0, 1);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
    assert!(
        game.card_conversion_quote(0, CardId::ClayOven, 0, 1)
            .is_err()
    );
}
#[test]
fn g_mooch_partial_field_end_preserves_access_and_full_harvest_end_expires_it() {
    let mut game = play_fixture(&[CardId::Fireplace2], &[]);
    choose_peer(&mut game);
    for target in ["harvest-field", "harvest"] {
        let op = game.operation(target, None).unwrap();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Work,
            game.state.round,
            &op,
            Some(Boundary::End),
            Some(0),
            rounds::LifecycleEffect::None,
        ));
        game.refresh_lifecycle_state();
        until(&mut game, |g| g.state.lifecycle.is_empty());
        assert_eq!(
            game.conversion_source(0, CardId::Fireplace2, 0).is_ok(),
            target != "harvest"
        );
    }
}

// Completed cooking and baking use the decision user's stock and equipment quota.
fn mooch_extra_apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("mooch-extra-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn mooch_extra_until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..350 {
        if ready(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
                .map_or(
                    Command::FinishTiming {
                        player: timing.player,
                    },
                    |choice| {
                        game.legal_actions()
                            .into_iter()
                            .find(|command| {
                                matches!(command,
                        Command::ChooseEffect { key, .. } | Command::ChooseEffectOption { key, .. }
                        if *key == choice.key)
                            })
                            .expect("executable mandatory continuation")
                    },
                )
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        mooch_extra_apply(game, command);
    }
    panic!("bounded Mooch operation continuation");
}
fn mooch_extra_settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}
fn mooch_extra_choice(game: &mut Game, owner: usize, peer: usize) -> Command {
    mooch_extra_until(game, |game| {
        game.legal_actions().iter().any(|command| matches!(command,
        Command::ChooseEffectOption { player, option: rule_actions::EffectOption::MoochPlayer { player: other_player }, .. }
        if *player == owner && *other_player == peer))
    });
    game.legal_actions().into_iter().find(|command| matches!(command,
        Command::ChooseEffectOption { player, option: rule_actions::EffectOption::MoochPlayer { player: other_player }, .. }
        if *player == owner && *other_player == peer)).unwrap()
}
fn mooch_extra_play(game: &mut Game, owner: usize, peer: usize) {
    game.state.current_player = Some(owner);
    mooch_extra_apply(
        game,
        Command::Place {
            player: owner,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let play = Command::ChooseCard {
        player: owner,
        card: mooch(),
        cost: CostChoice::Resources,
    };
    mooch_extra_until(game, |game| game.legal_actions().contains(&play));
    mooch_extra_apply(game, play);
    let choose = mooch_extra_choice(game, owner, peer);
    mooch_extra_apply(game, choose);
    mooch_extra_until(game, mooch_extra_settled);
}
fn mooch_extra_fixture(owner: usize, active: &[(usize, CardId)]) -> Game {
    let mut game = Game::new(41, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[owner].push(mooch());
    for &(player, card) in active {
        if cards::metadata(card).kind != cards::CardKind::MajorImprovement {
            hands[player].push(card);
        }
    }
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 100),
            (Good::Wood, 20),
            (Good::Clay, 20),
            (Good::Reed, 20),
            (Good::Stone, 20),
            (Good::Grain, 6),
            (Good::Vegetable, 1),
        ]);
    }
    for &(player, card) in active {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                player,
                card,
                &game.state.players[player].inventory,
                CostChoice::Resources,
                game.card_play_conditions(player, Some(0)),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    mooch_extra_play(&mut game, owner, 1);
    game
}
fn mooch_extra_enter_feeding(game: &mut Game, player: usize) {
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    mooch_extra_until(game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == player)
    });
}
fn mooch_extra_recipe(card: CardId, input: Good) -> usize {
    cards::card(card)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&input))
        .unwrap()
}

#[test]
fn g_mooch_extra_normal_eg_mandatory_peer_save_retry_undo_public_record() {
    let mut game = (0..512)
        .map(|seed| Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap())
        .find(|game| game.state.card_table.hand(0).unwrap().contains(&mooch()))
        .expect("normal E/G occupation deal contains Mooch");
    let before = game.state.clone();
    mooch_extra_apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let play = Command::ChooseCard {
        player: 0,
        card: mooch(),
        cost: CostChoice::Resources,
    };
    mooch_extra_until(&mut game, |game| game.legal_actions().contains(&play));
    mooch_extra_apply(&mut game, play);
    let choose = mooch_extra_choice(&mut game, 0, 1);
    let key = match &choose {
        Command::ChooseEffectOption { key, .. } => *key,
        _ => unreachable!(),
    };
    let timing = game.timing_observation().unwrap();
    assert_eq!(
        timing
            .choices
            .iter()
            .find(|choice| choice.key == key)
            .unwrap()
            .execution,
        abilities::Execution::Mandatory
    );
    assert!(
        !game
            .legal_actions()
            .contains(&Command::FinishTiming { player: 0 })
    );
    for other in [0, PLAYER_COUNT] {
        let unchanged = game.clone();
        assert!(
            game.apply(
                "mooch-invalid-peer",
                Command::ChooseEffectOption {
                    player: 0,
                    key,
                    option: rule_actions::EffectOption::MoochPlayer { player: other },
                },
            )
            .is_err()
        );
        assert_eq!(game, unchanged);
    }
    let decision = game.record_decision(&choose).unwrap().unwrap();
    assert_eq!(decision.resolve(&game).unwrap(), choose);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("mooch-normal-peer", choose.clone()).unwrap();
    assert_eq!(
        game.apply("mooch-normal-peer", choose.clone()).unwrap(),
        receipt
    );
    restored.apply("mooch-normal-peer", choose).unwrap();
    assert_eq!(game, restored);
    mooch_extra_until(&mut game, mooch_extra_settled);
    mooch_extra_until(&mut restored, mooch_extra_settled);
    assert_eq!(game, restored);
    let access = game.state.mooch_access.as_ref().unwrap();
    assert_eq!(access.other_player, 1);
    assert_eq!(access.source.owner, 0);
    assert_eq!(access.source.card, mooch());
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none()
                && matches!(&event.result,
        Some(rounds::LifecycleResult::MoochSelection { access: result }) if result == access))
            .count(),
        1
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    mooch_extra_apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_mooch_extra_peer_oven_qualifies_own_meat_seller_and_keeps_bake_limit() {
    let mut game = mooch_extra_fixture(0, &[(0, CardId::MeatSeller), (1, CardId::StoneOven)]);
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::StoneOven)
    );
    let peer_stock = game.state.players[1].inventory.clone();
    game.state.current_player = Some(0);
    game.state.players[0].inventory.insert(Good::Cattle, 1);
    let food = game.state.players[0].inventory[&Good::Food];
    let meat = Command::ConvertCard {
        player: 0,
        card: CardId::MeatSeller,
        recipe_index: mooch_extra_recipe(CardId::MeatSeller, Good::Cattle),
        units: 1,
    };
    assert!(game.legal_actions().contains(&meat));
    mooch_extra_apply(&mut game, meat);
    mooch_extra_until(&mut game, mooch_extra_settled);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 4);
    assert_eq!(game.state.players[1].inventory, peer_stock);
    game.state.round = game.scheduled_space_round("sow_and_bake").unwrap();
    if !game
        .state
        .spaces
        .iter()
        .any(|space| space.id == "sow_and_bake")
    {
        game.state.spaces.push(round_space("sow_and_bake"));
    }
    game.state.current_player = Some(0);
    mooch_extra_apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "sow_and_bake".into(),
        },
    );
    let recipe_index = mooch_extra_recipe(CardId::StoneOven, Good::Grain);
    let begin = Command::BeginBake {
        player: 0,
        card: CardId::StoneOven,
        recipe_index,
        units: 1,
    };
    mooch_extra_until(&mut game, |game| game.legal_actions().contains(&begin));
    let food = game.state.players[0].inventory[&Good::Food];
    mooch_extra_apply(&mut game, begin);
    mooch_extra_until(&mut game, |game| {
        game.baking_observation()
            .is_some_and(|baking| !baking.may_decline)
    });
    let second = Command::ConvertCard {
        player: 0,
        card: CardId::StoneOven,
        recipe_index,
        units: 1,
    };
    assert!(game.legal_actions().contains(&second));
    mooch_extra_apply(&mut game, second.clone());
    mooch_extra_until(&mut game, |game| {
        game.baking_observation()
            .is_some_and(|baking| baking.baked_grain == 2)
    });
    assert!(!game.legal_actions().contains(&second));
    let unchanged = game.clone();
    assert!(game.apply("mooch-third-oven-grain", second).is_err());
    assert_eq!(game, unchanged);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 8);
    assert_eq!(game.state.players[1].inventory, peer_stock);
    assert!(
        game.state
            .conversion_usage
            .iter()
            .any(|usage| matches!(usage.source,
        mooch::ConversionSource::Mooch { equipment, access } if equipment.owner == 1
        && equipment.card == CardId::StoneOven && access.user() == 0)
                && usage.used_input == 2)
    );
    mooch_extra_apply(&mut game, Command::FinishBake { player: 0 });
    mooch_extra_until(&mut game, mooch_extra_settled);
}

#[test]
fn g_mooch_extra_joinery_harvest_quota_is_user_local_and_windmill_has_no_owner_fee() {
    let mut game = mooch_extra_fixture(0, &[(1, CardId::Joinery), (1, CardId::Windmill)]);
    mooch_extra_enter_feeding(&mut game, 0);
    let peer_stock = game.state.players[1].inventory.clone();
    let food = game.state.players[0].inventory[&Good::Food];
    let wood = game.state.players[0].inventory[&Good::Wood];
    let joinery = Command::ConvertCard {
        player: 0,
        card: CardId::Joinery,
        recipe_index: 0,
        units: 1,
    };
    mooch_extra_apply(&mut game, joinery.clone());
    mooch_extra_until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood - 1);
    assert!(!game.legal_actions().contains(&joinery));
    let source = game.conversion_source(0, CardId::Joinery, 0).unwrap();
    let before_windmill = game.state.players[0].inventory[&Good::Food];
    mooch_extra_apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Windmill,
            recipe_index: 0,
            units: 1,
        },
    );
    mooch_extra_until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before_windmill + 2
    );
    assert_eq!(game.state.players[1].inventory, peer_stock);
    mooch_extra_until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
    });
    let user_stock = game.state.players[0].inventory.clone();
    let food = game.state.players[1].inventory[&Good::Food];
    let wood = game.state.players[1].inventory[&Good::Wood];
    let own = Command::ConvertCard {
        player: 1,
        card: CardId::Joinery,
        recipe_index: 0,
        units: 1,
    };
    assert!(game.legal_actions().contains(&own));
    assert_ne!(
        source.use_key(),
        game.conversion_source(1, CardId::Joinery, 0)
            .unwrap()
            .use_key()
    );
    mooch_extra_apply(&mut game, own);
    mooch_extra_until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
    });
    assert_eq!(game.state.players[1].inventory[&Good::Food], food + 2);
    assert_eq!(game.state.players[1].inventory[&Good::Wood], wood - 1);
    assert_eq!(game.state.players[0].inventory, user_stock);
}

#[test]
fn g_mooch_extra_actual_jack_borrow_uses_original_peer_without_reselection_or_expiry_extension() {
    let mut game = mooch_extra_fixture(2, &[(0, CardId::JackOfAllTrades), (1, CardId::Fireplace2)]);
    let original = game.state.mooch_access.clone().unwrap();
    let selections = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            matches!(
                event.result,
                Some(rounds::LifecycleResult::MoochSelection { .. })
            )
        })
        .count();
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    mooch_extra_until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "harvest-feeding"
                && timing.player == 0
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    mooch_extra_apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: mooch(),
            },
        },
    );
    mooch_extra_until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    let borrowed = game.state.card_table.rule_source(0, mooch()).unwrap();
    assert!(matches!(
        borrowed,
        occupation_sources::RuleSource::Borrowed { .. }
    ));
    assert_eq!(game.state.mooch_access.as_ref(), Some(&original));
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| matches!(
                event.result,
                Some(rounds::LifecycleResult::MoochSelection { .. })
            ))
            .count(),
        selections
    );
    let peer_stock = game.state.players[1].inventory.clone();
    let lender_stock = game.state.players[2].inventory.clone();
    let food = game.state.players[0].inventory[&Good::Food];
    let recipe_index = mooch_extra_recipe(CardId::Fireplace2, Good::Vegetable);
    assert!(
        matches!(game.conversion_source(0, CardId::Fireplace2, recipe_index).unwrap(),
        mooch::ConversionSource::Mooch { equipment, access } if equipment.owner == 1 && access == borrowed)
    );
    mooch_extra_apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index,
            units: 1,
        },
    );
    mooch_extra_until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    assert_eq!(game.state.players[1].inventory, peer_stock);
    assert_eq!(game.state.players[2].inventory, lender_stock);
    mooch_extra_until(&mut game, |game| {
        game.state.lifecycle_trace.iter().any(|event| {
            event.operation.target == "harvest" && event.boundary == Some(Boundary::End)
        })
    });
    assert_eq!(game.state.mooch_access.as_ref(), Some(&original));
    assert!(game.mooch_cards(0).is_empty());
    assert!(game.mooch_cards(2).is_empty());
    assert!(
        game.conversion_source(2, CardId::Fireplace2, recipe_index)
            .is_err()
    );
}
#[test]
fn g_mooch_snapshot_rejects_invalid_player_and_unrelated_grant() {
    let mut game = play_fixture(&[CardId::Fireplace2], &[]);
    choose_peer(&mut game);
    let access = game.state.mooch_access.clone().unwrap();
    for player in [access.source.owner, PLAYER_COUNT] {
        let mut value = serde_json::to_value(&access).unwrap();
        value["other_player"] = serde_json::json!(player);
        assert!(serde_json::from_value::<mooch::MoochAccess>(value).is_err());
    }
    let mut value =
        serde_json::to_value(game.conversion_source(0, CardId::Fireplace2, 0).unwrap()).unwrap();
    value["access"] = serde_json::to_value(occupation_sources::RuleSource::Physical {
        source: game
            .state
            .card_table
            .rule_source(1, CardId::Fireplace2)
            .unwrap()
            .physical(),
    })
    .unwrap();
    assert!(serde_json::from_value::<mooch::ConversionSource>(value).is_err());
}
#[test]
fn g_mooch_batch_keeps_owned_and_foreign_equipment_sources_and_rejects_lost_access() {
    let mut game = play_fixture(&[CardId::Fireplace2], &[CardId::Fireplace3]);
    choose_peer(&mut game);
    let selections = vec![
        CardConversionSelection {
            card: CardId::Fireplace2,
            recipe_index: 0,
            units: 1,
        },
        CardConversionSelection {
            card: CardId::Fireplace3,
            recipe_index: 0,
            units: 1,
        },
    ];
    let food = game.state.players[0].inventory[&Good::Food];
    let before = game.clone();
    let command = Command::ConvertCardBatch {
        player: 0,
        selections,
    };
    apply(&mut game, command.clone());
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::ConvertCardBatch { .. }
            )
        })
    });
    let mut revoked = game.clone();
    let activation = revoked
        .state
        .card_table
        .activation(mooch())
        .unwrap()
        .event_id;
    let id = revoked.allocate_id().unwrap();
    revoked
        .state
        .card_table
        .deactivate_occupation(0, mooch(), activation, id)
        .unwrap();
    let unchanged = revoked.clone();
    assert!(
        revoked
            .apply("mooch-stale-batch", Command::Advance)
            .is_err()
    );
    assert_eq!(revoked, unchanged);
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 4);
    let contributions = game
        .state
        .lifecycle_trace
        .iter()
        .find_map(|e| {
            if e.boundary.is_none()
                && let Some(LifecycleResult::CardConversionBatch { contributions, .. }) = &e.result
            {
                Some(contributions)
            } else {
                None
            }
        })
        .unwrap();
    assert!(
        contributions.iter().any(
            |c| matches!(c.source,mooch::ConversionSource::Owned {source} if source.user()==0)
        )
    );
    assert!(contributions.iter().any(|c| matches!(c.source,mooch::ConversionSource::Mooch {equipment,access} if equipment.owner==1 && access.user()==0)));
    assert_eq!(
        game.state.players[1].inventory,
        before.state.players[1].inventory
    );
}
#[test]
fn g_mooch_earned_deferred_food_survives_access_loss_and_goes_to_conversion_user() {
    let mut game = play_fixture(&[CardId::BeerMuseum], &[]);
    choose_peer(&mut game);
    mooch_extra_enter_feeding(&mut game, 0);
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::BeerMuseum,
            recipe_index: 0,
            units: 1,
        },
    );
    until(&mut game, |g| {
        g.feeding_observation().is_some_and(|f| f.player == 0)
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food);
    let promise = game.state.deferred_conversion_outputs.first().unwrap();
    assert!(
        matches!(promise.source,mooch::ConversionSource::Mooch {equipment,access} if equipment.owner==1 && access.user()==0)
    );
    let source = game.state.card_table.activation(mooch()).unwrap().event_id;
    let id = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, mooch(), source, id)
        .unwrap();
    game.state.round = 5;
    game.state.phase = Phase::Work;
    game.state.current_player = None;
    game.state.lifecycle.clear();
    let field = game.operation("harvest-field", None).unwrap();
    game.state.lifecycle.push_back(LifecycleStep::new(
        Phase::Work,
        5,
        &field,
        None,
        None,
        rounds::LifecycleEffect::DispatchDeferredConversionOutputs { owner: None },
    ));
    game.refresh_lifecycle_state();
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 6);
    assert!(game.state.deferred_conversion_outputs.is_empty());
}

#[test]
fn g_mooch_baking_field_forced_bake_can_use_a_foreign_oven() {
    let mut game = mooch_extra_fixture(
        0,
        &[
            (0, CardId::Woodcutter),
            (0, CardId::ClayWorker),
            (0, CardId::Fireplace2),
            (0, CardId::BakingField),
            (1, CardId::ClayOven),
        ],
    );
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::BakingField)
        .unwrap();
    game.state.players[0]
        .card_crops
        .sow(source, 0, farm::Crop::Grain, 0)
        .unwrap();
    let peer_stock = game.state.players[1].inventory.clone();
    let initial_food = game.state.players[0].inventory[&Good::Food];
    let initial_grain = game.state.players[0].inventory[&Good::Grain];
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    mooch_extra_until(&mut game, |game| {
        game.baking_observation().is_some_and(|baking| {
            baking.player == 0
                && matches!(baking.source, BakingSource::CropReceipt { grain: 1, .. })
        })
    });
    assert_eq!(game.forced_baking_remaining(0), Some(1));
    let command = Command::ConvertCard {
        player: 0,
        card: CardId::ClayOven,
        recipe_index: mooch_extra_recipe(CardId::ClayOven, Good::Grain),
        units: 1,
    };
    assert!(game.legal_actions().contains(&command));
    mooch_extra_apply(&mut game, command);
    mooch_extra_until(&mut game, |game| {
        game.baking_observation()
            .is_some_and(|baking| baking.player == 0 && baking.baked_grain == 1)
    });
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        initial_food + 5
    );
    assert_eq!(game.state.players[0].inventory[&Good::Grain], initial_grain);
    assert_eq!(game.state.players[1].inventory, peer_stock);
    assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none()
        && matches!(&event.result,
            Some(LifecycleResult::CardConversion {
                source: mooch::ConversionSource::Mooch { equipment, access }, ..
            }) if equipment.card == CardId::ClayOven && equipment.owner == 1 && access.user() == 0)));
    mooch_extra_apply(&mut game, Command::FinishBake { player: 0 });
    mooch_extra_until(&mut game, |game| game.feeding_observation().is_some());
}

#[test]
fn g_mooch_foreign_oven_on_apprentice_marked_space_rewards_arrow_owner() {
    let mut game = mooch_extra_fixture(
        0,
        &[(1, CardId::ClayOven), (2, CardId::MasterBakersApprentice)],
    );
    let oven_source = game
        .state
        .card_table
        .physical_rule_source(1, CardId::ClayOven)
        .unwrap();
    let arrow_source = game
        .state
        .card_table
        .physical_rule_source(2, CardId::MasterBakersApprentice)
        .unwrap();
    game.state
        .card_table
        .place_baking_marker(marked_baking::BakingActionMarker {
            source: arrow_source,
            space: "forest".into(),
        })
        .unwrap();
    let peer_stock = game.state.players[1].inventory.clone();
    let user_food = game.state.players[0].inventory[&Good::Food];
    let user_grain = game.state.players[0].inventory[&Good::Grain];
    let arrow_food = game.state.players[2].inventory[&Good::Food];
    game.state.current_player = Some(0);
    mooch_extra_apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "forest".into(),
        },
    );
    mooch_extra_until(&mut game, |game| game.marked_action_observation().is_some());
    let selection = Command::ChooseMarkedAction {
        player: 0,
        choice: marked_baking::MarkedActionChoice::Bake {
            card: CardId::ClayOven,
            recipe_index: mooch_extra_recipe(CardId::ClayOven, Good::Grain),
            units: 1,
        },
    };
    assert!(game.legal_actions().contains(&selection));
    mooch_extra_apply(&mut game, selection);
    mooch_extra_until(&mut game, |game| {
        game.baking_observation()
            .is_some_and(|baking| baking.player == 0 && baking.baked_grain == 1)
    });
    mooch_extra_apply(&mut game, Command::FinishBake { player: 0 });
    mooch_extra_until(&mut game, mooch_extra_settled);
    assert_eq!(game.state.players[0].inventory[&Good::Food], user_food + 5);
    assert_eq!(
        game.state.players[0].inventory[&Good::Grain],
        user_grain - 1
    );
    assert_eq!(game.state.players[1].inventory, peer_stock);
    assert_eq!(
        game.state
            .card_table
            .physical_rule_source(1, CardId::ClayOven),
        Some(oven_source)
    );
    assert_eq!(game.state.players[2].inventory[&Good::Food], arrow_food + 1);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.boundary.is_none()
                && matches!(&event.result, Some(LifecycleResult::CardConversion {
            source: mooch::ConversionSource::Mooch { equipment, access }, ..
        }) if *equipment == oven_source && access.user() == 0))
    );
}
