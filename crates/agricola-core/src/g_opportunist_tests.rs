use super::*;
fn opportunist() -> CardId {
    CardId::try_from(108043).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("opportunist-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn activate(game: &mut Game, owner: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let stock = goods(&[
        (Good::Food, 30),
        (Good::Wood, 30),
        (Good::Clay, 30),
        (Good::Reed, 30),
        (Good::Stone, 30),
    ]);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            owner,
            card,
            &stock,
            CostChoice::Resources,
            game.card_play_conditions(owner, fee),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(owner);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}
fn fixture(extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![opportunist()];
    hands[0].extend(extra);
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, opportunist());
    game.state.players[0].inventory.clear();
    game
}
#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if stop(game) {
            return;
        }
        let c = game.timing_observation().map_or_else(
            || game.recommend().unwrap(),
            |t| {
                t.choices
                    .iter()
                    .find(|c| c.execution == abilities::Execution::Mandatory)
                    .map_or(Command::FinishTiming { player: t.player }, |c| {
                        Command::ChooseEffect {
                            player: t.player,
                            key: c.key,
                        }
                    })
            },
        );
        apply(game, c);
    }
    panic!("bounded opportunist operation {:?}", game.state.pending);
}
fn finish(game: &mut Game) {
    until(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
fn final_turn(game: &mut Game, player: usize) {
    game.state.players[player].workers[1] = Some("plow_field".into());
    game.state.current_player = Some(player);
}
fn place(game: &mut Game, player: usize, worker: usize, space: &str) {
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
}
fn offer(game: &Game) -> Option<(usize, BoundaryKey, Vec<Inventory>)> {
    let t = game.timing_observation()?;
    let c = t.choices.iter().find(|c| c.source_card == opportunist())?;
    let TimingEffect::ChooseReceive { options } = &c.effect else {
        panic!("actual resource choice")
    };
    Some((t.player, c.key, options.clone()))
}
fn until_offer_or_finished(game: &mut Game) {
    until(game, |g| {
        offer(g).is_some() || (g.state.pending.is_none() && g.state.lifecycle.is_empty())
    });
}
fn choose(game: &mut Game, good: Good) {
    let (player, key, _) = offer(game).unwrap();
    apply(
        game,
        Command::ChooseEffectOption {
            player,
            key,
            option: EffectOption::Receive {
                goods: goods(&[(good, 1)]),
            },
        },
    );
}
#[test]
fn g_opportunist_last_regular_action_receives_one_actual_chosen_new_material() {
    let mut game = fixture(&[]);
    final_turn(&mut game, 0);
    place(&mut game, 0, 0, "p5_reed_stone_wood");
    until_offer_or_finished(&mut game);
    assert_eq!(
        offer(&game).unwrap().2,
        vec![
            goods(&[(Good::Wood, 1)]),
            goods(&[(Good::Reed, 1)]),
            goods(&[(Good::Stone, 1)])
        ]
    );
    choose(&mut game, Good::Stone);
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Stone], 2);
    assert!(game.opportunist_final_action_taken(0));
    let receipts:Vec<_>=game.state.lifecycle_trace.iter().filter(|e|e.boundary.is_none()).filter(|e|matches!(&e.result,Some(LifecycleResult::AbilityReceipt{source,..}) if source.card()==opportunist())).collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].action_cause.unwrap().player, 0);
}
#[test]
fn g_opportunist_prior_direct_materials_are_global_and_existing_inventory_is_not_history() {
    let mut game = fixture(&[]);
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 10),
        (Good::Clay, 10),
        (Good::Reed, 10),
        (Good::Stone, 10),
    ]);
    game.state.current_player = Some(1);
    place(&mut game, 1, 0, "forest");
    finish(&mut game);
    final_turn(&mut game, 0);
    place(&mut game, 0, 0, "p5_reed_stone_wood");
    until_offer_or_finished(&mut game);
    assert_eq!(
        offer(&game).unwrap().2,
        vec![goods(&[(Good::Reed, 1)]), goods(&[(Good::Stone, 1)])]
    );
    let before = game.clone();
    let (player, key, _) = offer(&game).unwrap();
    assert!(
        game.apply(
            "wrong-old-material",
            Command::ChooseEffectOption {
                player,
                key,
                option: EffectOption::Receive {
                    goods: goods(&[(Good::Wood, 1)])
                }
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
}
#[test]
fn g_opportunist_prior_own_take_and_nonfinal_action_do_not_receive() {
    let mut game = fixture(&[]);
    place(&mut game, 0, 0, "forest");
    until_offer_or_finished(&mut game);
    assert!(offer(&game).is_none());
    assert!(!game.opportunist_final_action_taken(0));
    game.state.current_player = Some(0);
    place(&mut game, 0, 1, "p5_reed_stone_wood");
    until_offer_or_finished(&mut game);
    assert!(!offer(&game).unwrap().2.contains(&goods(&[(Good::Wood, 1)])));
}
#[test]
fn g_opportunist_card_materials_neither_qualify_nor_block_later_direct_takes() {
    let mut game = fixture(&[CardId::ClayWorker]);
    activate(&mut game, 0, CardId::ClayWorker);
    place(&mut game, 0, 0, "forest");
    finish(&mut game);
    assert!(
        game.state.players[0]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0)
            > 0
    );
    game.state.current_player = Some(0);
    place(&mut game, 0, 1, "clay_pit");
    until_offer_or_finished(&mut game);
    assert_eq!(offer(&game).unwrap().2, vec![goods(&[(Good::Clay, 1)])]);
    let mut only_base = fixture(&[CardId::ClayWorker]);
    activate(&mut only_base, 0, CardId::ClayWorker);
    final_turn(&mut only_base, 0);
    place(&mut only_base, 0, 0, "forest");
    until_offer_or_finished(&mut only_base);
    assert_eq!(
        offer(&only_base).unwrap().2,
        vec![goods(&[(Good::Wood, 1)])]
    );
}
#[test]
fn g_opportunist_actual_mail_coach_held_take_preserves_direct_material_provenance() {
    let mut game = fixture(&[]);
    game.state.card_table = CardTable::new([
        vec![opportunist()],
        vec![CardId::MailCoachDriver],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, opportunist());
    activate(&mut game, 1, CardId::MailCoachDriver);
    final_turn(&mut game, 0);
    place(&mut game, 0, 0, "forest");
    until_offer_or_finished(&mut game);
    assert_eq!(offer(&game).unwrap().2, vec![goods(&[(Good::Wood, 1)])]);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        0
    );
    choose(&mut game, Good::Wood);
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 1);
}
#[test]
fn g_opportunist_actual_receipt_closes_hired_guest_but_decline_does_not() {
    let mut game = fixture(&[CardId::HiredHelpers, CardId::AnimalFarm]);
    activate(&mut game, 0, CardId::HiredHelpers);
    game.state.players[0].inventory.insert(Good::Sheep, 1);
    game.state.players[0].inventory.insert(Good::Boar, 1);
    activate(&mut game, 0, CardId::AnimalFarm);
    for p in 1..PLAYER_COUNT {
        game.state.players[p]
            .workers
            .fill(Some("occupation".into()));
    }
    final_turn(&mut game, 0);
    place(&mut game, 0, 0, "forest");
    until_offer_or_finished(&mut game);
    let mut declined = game.clone();
    let t = declined.timing_observation().unwrap();
    apply(&mut declined, Command::FinishTiming { player: t.player });
    finish(&mut declined);
    assert!(!declined.opportunist_final_action_taken(0));
    assert!(
        declined
            .legal_actions()
            .contains(&Command::ActivateTemporaryGuest {
                player: 0,
                card: CardId::HiredHelpers,
                animal: None
            })
    );
    assert!(
        declined
            .legal_actions()
            .contains(&Command::ActivateTemporaryGuest {
                player: 0,
                card: CardId::AnimalFarm,
                animal: Some(Good::Sheep)
            })
    );
    choose(&mut game, Good::Wood);
    finish(&mut game);
    assert!(game.opportunist_final_action_taken(0));
    assert!(
        !game
            .legal_actions()
            .contains(&Command::ActivateTemporaryGuest {
                player: 0,
                card: CardId::AnimalFarm,
                animal: Some(Good::Sheep)
            })
    );
    assert!(
        !game
            .legal_actions()
            .contains(&Command::ActivateTemporaryGuest {
                player: 0,
                card: CardId::HiredHelpers,
                animal: None
            })
    );
}
#[test]
fn g_opportunist_explicit_hired_commitment_preserves_last_action_for_the_real_guest() {
    let mut game = fixture(&[CardId::HiredHelpers]);
    activate(&mut game, 0, CardId::HiredHelpers);
    for p in 1..PLAYER_COUNT {
        game.state.players[p]
            .workers
            .fill(Some("occupation".into()));
    }
    final_turn(&mut game, 0);
    place(&mut game, 0, 0, "forest");
    assert!(
        game.legal_actions()
            .contains(&Command::CommitTemporaryGuest {
                player: 0,
                card: CardId::HiredHelpers
            })
    );
    apply(
        &mut game,
        Command::CommitTemporaryGuest {
            player: 0,
            card: CardId::HiredHelpers,
        },
    );
    until_offer_or_finished(&mut game);
    assert!(offer(&game).is_none());
    apply(
        &mut game,
        Command::ActivateTemporaryGuest {
            player: 0,
            card: CardId::HiredHelpers,
            animal: None,
        },
    );
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "clay_pit".into(),
        },
    );
    until_offer_or_finished(&mut game);
    assert_eq!(offer(&game).unwrap().2, vec![goods(&[(Good::Clay, 1)])]);
    choose(&mut game, Good::Clay);
    finish(&mut game);
    assert!(game.opportunist_final_action_taken(0));
}
fn pond_fixture() -> Game {
    let mut game = fixture(&[CardId::PondWatchman, CardId::HiredHelpers]);
    activate(&mut game, 0, CardId::PondWatchman);
    activate(&mut game, 0, CardId::HiredHelpers);
    for p in 1..PLAYER_COUNT {
        game.state.players[p]
            .workers
            .fill(Some("occupation".into()));
    }
    place(&mut game, 0, 0, "fishing");
    finish(&mut game);
    game.state.current_player = Some(0);
    place(&mut game, 0, 1, "clay_pit");
    until_offer_or_finished(&mut game);
    game
}
#[test]
fn g_opportunist_declined_regular_bonus_can_receive_from_actual_final_pond_move() {
    let mut game = pond_fixture();
    let t = game.timing_observation().unwrap();
    apply(&mut game, Command::FinishTiming { player: t.player });
    finish(&mut game);
    apply(&mut game, Command::PassOptionalGuestTurn { player: 0 });
    let move_command = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c,Command::MoveFamily{space,..} if space=="forest"))
        .unwrap();
    apply(&mut game, move_command);
    until_offer_or_finished(&mut game);
    assert_eq!(offer(&game).unwrap().2, vec![goods(&[(Good::Wood, 1)])]);
    let (_, key, _) = offer(&game).unwrap();
    assert_eq!(key.ability_index(), Some(1));
    assert!(
        game.action_receipt_facts()
            .unwrap()
            .goods
            .placement
            .is_none()
    );
    assert!(
        game.action_receipt_facts()
            .unwrap()
            .goods
            .movement
            .is_some()
    );
    choose(&mut game, Good::Wood);
    finish(&mut game);
    assert!(game.opportunist_final_action_taken(0));
    assert!(game.temporary_guest_choices().is_empty());
}
#[test]
fn g_opportunist_taken_regular_bonus_closes_future_optional_pond_move() {
    let mut game = pond_fixture();
    choose(&mut game, Good::Clay);
    finish(&mut game);
    assert!(game.opportunist_final_action_taken(0));
    assert!(game.legal_actions().iter().all(|c| !matches!(
        c,
        Command::MoveFamily { player: 0, .. } | Command::ActivateTemporaryGuest { player: 0, .. }
    )));
}
#[test]
fn g_opportunist_actual_receipt_scopes_work_adult_growth_to_this_actor_and_round() {
    let mut game = fixture(&[CardId::LateBloomer]);
    activate(&mut game, 0, CardId::LateBloomer);
    let cell = farm::CellId::new(0, 1).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap()
        .0;
    for p in 1..PLAYER_COUNT {
        game.state.players[p].workers.resize(3, None);
    }
    final_turn(&mut game, 0);
    place(&mut game, 0, 0, "forest");
    until_offer_or_finished(&mut game);
    assert!(!game.adult_family_growth_choices(0).is_empty());
    choose(&mut game, Good::Wood);
    finish(&mut game);
    assert!(game.adult_family_growth_choices(0).is_empty());
    assert!(!game.opportunist_final_action_taken(1));
    let mut harvest = game.clone();
    harvest.state.phase = Phase::Harvest;
    let source = harvest
        .state
        .card_table
        .rule_source(0, CardId::LateBloomer)
        .unwrap();
    assert_eq!(
        harvest
            .grow_adult_family_body(0, source, None, false)
            .unwrap()
            .after_count,
        3
    );
    game.state.round = 2;
    game.state.phase = Phase::Work;
    assert!(!game.opportunist_final_action_taken(0));
    assert!(!game.adult_family_growth_choices(0).is_empty());
}
#[test]
fn g_opportunist_selected_resource_save_retry_undo_uses_actual_ability_receipt() {
    let mut game = fixture(&[]);
    final_turn(&mut game, 0);
    let before = game.clone();
    place(&mut game, 0, 0, "forest");
    until_offer_or_finished(&mut game);
    let (player, key, _) = offer(&game).unwrap();
    let c = Command::ChooseEffectOption {
        player,
        key,
        option: EffectOption::Receive {
            goods: goods(&[(Good::Wood, 1)]),
        },
    };
    game.apply("new-wood", c.clone()).unwrap();
    let after = game.clone();
    game.apply("new-wood", c).unwrap();
    assert_eq!(game, after);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(game, saved);
    assert!(game.opportunist_final_action_taken(0));
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before.state);
}

#[test]
fn g_opportunist_borrowed_receipt_rewards_and_closes_only_the_effective_user() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![opportunist()],
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, opportunist());
    activate(&mut game, 1, CardId::JackOfAllTrades);
    let copied = game
        .state
        .card_table
        .physical_rule_source(0, opportunist())
        .unwrap();
    let jack = game
        .state
        .card_table
        .physical_rule_source(1, CardId::JackOfAllTrades)
        .unwrap();
    let event_id = game.allocate_id().unwrap();
    game.state
        .card_table
        .install_occupation_lease(occupation_sources::OccupationLease {
            source: occupation_sources::BorrowedRuleSource {
                jack,
                copied,
                event_id,
            },
            expiry: occupation_sources::LeaseExpiry::WorkPhaseEnd {
                event_id: game.state.round_context.work_id,
            },
        })
        .unwrap();
    game.state.players[1].inventory.clear();
    let original = game.state.players[0].inventory.clone();
    final_turn(&mut game, 1);
    place(&mut game, 1, 0, "p5_reed_stone_wood");
    until_offer_or_finished(&mut game);
    choose(&mut game, Good::Reed);
    finish(&mut game);
    assert_eq!(game.state.players[1].inventory[&Good::Reed], 2);
    assert_eq!(game.state.players[0].inventory, original);
    assert!(game.opportunist_final_action_taken(1));
    assert!(!game.opportunist_final_action_taken(0));
    assert!(game.state.lifecycle_trace.iter().any(|e| matches!(&e.result, Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card()==opportunist() && matches!(source.source, occupation_sources::RuleSource::Borrowed{..}) && source.source.user()==1)));
}
fn acrobat_fixture() -> Game {
    let mut game = fixture(&[CardId::Acrobat, CardId::PondWatchman]);
    activate(&mut game, 0, CardId::PondWatchman);
    game.state.players[0].inventory.insert(Good::Food, 4);
    game.state.players[0].workers.resize(3, None);
    let cell = farm::CellId::new(0, 1).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap()
        .0;
    for p in 1..PLAYER_COUNT {
        game.state.players[p]
            .workers
            .fill(Some(format!("fixture-{p}")));
    }
    place(&mut game, 0, 0, "occupation");
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let play = game
        .card_choices_for_card_at(0, "occupation", CardId::Acrobat)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play);
    finish(&mut game);
    place(&mut game, 0, 1, "fishing");
    finish(&mut game);
    place(&mut game, 0, 2, "p5_build_room_or_traveling_players");
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    finish(&mut game);
    game
}
#[test]
fn g_opportunist_actual_pond_bonus_closes_remaining_acrobat_move_while_decline_keeps_it() {
    let mut game = acrobat_fixture();
    let movement = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c,Command::MoveFamily{space,..}if space=="forest"))
        .unwrap();
    apply(&mut game, movement);
    until_offer_or_finished(&mut game);
    assert_eq!(offer(&game).unwrap().2, vec![goods(&[(Good::Wood, 1)])]);
    let mut declined = game.clone();
    let t = declined.timing_observation().unwrap();
    apply(&mut declined, Command::FinishTiming { player: t.player });
    finish(&mut declined);
    assert!(!declined.opportunist_final_action_taken(0));
    let second = declined.legal_actions().into_iter().find(|c|matches!(c,Command::MoveFamily{source:CardId::Acrobat,space,..}if space=="grain_seeds")).unwrap();
    apply(&mut declined, second);
    until_offer_or_finished(&mut declined);
    assert!(offer(&declined).is_none());
    assert!(!declined.opportunist_final_action_taken(0));
    assert_eq!(declined.state.players[0].inventory[&Good::Grain], 1);
    choose(&mut game, Good::Wood);
    finish(&mut game);
    assert!(game.opportunist_final_action_taken(0));
    assert!(
        game.legal_actions()
            .iter()
            .all(|c| !matches!(c, Command::MoveFamily { player: 0, .. }))
    );
}
fn normal_step(game: &mut Game) {
    let actions = game.legal_actions();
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
    } else if game.state.lifecycle.is_empty()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    {
        let player = game.state.pending.as_ref().unwrap().player;
        if game.state.pending.as_ref().unwrap().space == "occupation" && player == 0 {
            game.card_choices_for_card_at(0, "occupation", opportunist())
                .into_iter()
                .next()
                .unwrap()
        } else if game.state.pending.as_ref().unwrap().space == "p5_build_room_or_traveling_players"
        {
            Command::ChooseTravelingPlayers { player }
        } else if actions.contains(&Command::FinishAction { player }) {
            Command::FinishAction { player }
        } else {
            actions
                .into_iter()
                .find(|c| matches!(c, Command::ChooseFarm { .. }))
                .unwrap()
        }
    } else if game.state.phase == Phase::Work
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
    {
        let player = game.state.current_player.unwrap();
        if player == 0 {
            let space = if game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&opportunist())
            {
                "occupation"
            } else {
                "forest"
            };
            actions
                .into_iter()
                .find(|c| matches!(c,Command::Place{space:actual,..}if actual==space))
                .unwrap()
        } else {
            actions.into_iter().find(|c|matches!(c,Command::Place{space,..}if ["fishing","day_laborer","grain_seeds","reed_bank","clay_pit","p5_clay_3","plow_field","p5_build_room_or_traveling_players"].contains(&space.as_str()))).unwrap()
        }
    } else {
        Command::Advance
    };
    apply(game, command);
}
#[test]
fn g_opportunist_short_normal_g_deal_actual_bonus_save_retry_undo_public_replay() {
    let seed = (0..2000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&opportunist())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
    for _ in 0..300 {
        if offer(&game).is_some() {
            break;
        }
        assert_eq!(game.state.round, 1);
        normal_step(&mut game);
    }
    let (player, key, options) = offer(&game).unwrap();
    assert_eq!(options, vec![goods(&[(Good::Wood, 1)])]);
    let before = game.state.clone();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let command = Command::ChooseEffectOption {
        player,
        key,
        option: EffectOption::Receive {
            goods: goods(&[(Good::Wood, 1)]),
        },
    };
    let accepted = game.apply("normal-new-wood", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-new-wood", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    saved.apply("normal-new-wood", command).unwrap();
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 4);
    assert!(game.opportunist_final_action_taken(0));
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert!(undone.state.pending.is_none());
    assert_eq!(undone.state.players[0].workers[1], None);
    assert!(before.pending.is_some());
    game.validate().unwrap();
    for _ in 0..100 {
        if !game.automatic_advance_available() {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert_eq!(game.state.round, 1);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn g_opportunist_mandatory_golem_second_action_prevents_a_first_action_bonus() {
    let mut game = fixture(&[CardId::Golem]);
    game.state.players[0].inventory = goods(&[(Good::Clay, 2), (Good::Food, 4)]);
    activate(&mut game, 0, CardId::CookingHearth4);
    place(&mut game, 0, 0, "starting_player");
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::Golem,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Golem,
            cost: CostChoice::Resources,
        },
    );
    finish(&mut game);
    for p in &mut game.state.players {
        p.workers.fill(Some("occupation".into()));
    }
    game.state.current_player = None;
    game.state.phase = Phase::WorkPhaseComplete;
    until(&mut game, |g| {
        g.state.round == 2
            && g.state.phase == Phase::Work
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    assert!(
        game.golem_first_repeat(0, WorkerRef::Family { index: 0 })
            .is_some()
    );
    final_turn(&mut game, 0);
    place(&mut game, 0, 0, "forest");
    until_offer_or_finished(&mut game);
    assert!(offer(&game).is_none());
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 9);
    assert!(!game.opportunist_final_action_taken(0));
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|e| e.actor == 0 && e.stage == Stage::ActionUseAfter && e.space == "forest")
            .count(),
        2
    );
}

#[test]
fn g_opportunist_last_regular_action_can_decline_or_keep_late_sleeper_guest() {
    let mut game = fixture(&[CardId::LateSleeper]);
    activate(&mut game, 0, CardId::LateSleeper);
    for player in &mut game.state.players {
        player.workers.fill(Some("occupation".into()));
    }
    game.state.current_player = None;
    game.state.phase = Phase::WorkPhaseComplete;
    until(&mut game, |game| game.late_sleep_observation().is_some());
    let announcement = game.late_sleep_observation().unwrap();
    apply(
        &mut game,
        Command::ChooseLateSleep {
            player: 0,
            source: announcement.source,
            sleep: true,
        },
    );
    until(&mut game, |game| {
        game.state.phase == Phase::Work && game.state.lifecycle.is_empty()
    });
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some("occupation".into()));
    }
    final_turn(&mut game, 0);
    let mut keg_pending = game.clone();
    keg_pending.state.players[0]
        .guest_workers
        .push(worker_availability::GuestWorker {
            timing: worker_availability::GuestPlacementTiming::AfterOrdinaryPeople,
            use_decision: worker_availability::GuestUseDecision::Undecided,
            round: keg_pending.state.round,
            space: None,
        });
    place(&mut keg_pending, 0, 0, "forest");
    until_offer_or_finished(&mut keg_pending);
    assert_eq!(
        offer(&keg_pending).unwrap().2,
        vec![goods(&[(Good::Wood, 1)])]
    );
    let mut decline_bonus = keg_pending.clone();
    let timing = decline_bonus.timing_observation().unwrap();
    apply(
        &mut decline_bonus,
        Command::FinishTiming {
            player: timing.player,
        },
    );
    finish(&mut decline_bonus);
    assert_eq!(
        decline_bonus.state.players[0].guest_workers[1].use_decision,
        worker_availability::GuestUseDecision::Undecided
    );
    apply(
        &mut decline_bonus,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "clay_pit".into(),
        },
    );
    until(&mut decline_bonus, |game| {
        game.delayed_guest_offer().is_some()
    });
    assert_eq!(decline_bonus.delayed_guest_offer(), Some((0, 1)));
    let decide_keg = |use_guest| Command::ChooseDelayedGuest {
        player: 0,
        guest: 1,
        use_guest,
    };
    assert!(decline_bonus.legal_actions().contains(&decide_keg(false)));
    assert!(decline_bonus.legal_actions().contains(&decide_keg(true)));
    let mut accept_keg = decline_bonus.clone();
    apply(&mut accept_keg, decide_keg(true));
    assert_eq!(
        accept_keg.state.players[0].guest_workers[1].use_decision,
        worker_availability::GuestUseDecision::Accepted
    );
    until(&mut accept_keg, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::PlaceGuest {
                    player: 0,
                    guest: 1,
                    ..
                }
            )
        })
    });
    let placement = accept_keg
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::PlaceGuest {
                    player: 0,
                    guest: 1,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut accept_keg, placement);
    finish(&mut accept_keg);
    assert!(accept_keg.state.players[0].guest_workers[1].space.is_some());
    apply(&mut decline_bonus, decide_keg(false));
    assert_eq!(
        decline_bonus.state.players[0].guest_workers[1].use_decision,
        worker_availability::GuestUseDecision::Declined
    );

    choose(&mut keg_pending, Good::Wood);
    finish(&mut keg_pending);
    assert!(keg_pending.opportunist_final_action_taken(0));
    assert_eq!(keg_pending.state.players[0].guest_workers[0].space, None);
    assert_eq!(keg_pending.state.players[0].guest_workers[1].space, None);
    assert!(!keg_pending.legal_actions().iter().any(|command| matches!(
        command,
        Command::PlaceGuest { player: 0, .. }
            | Command::ChooseDelayedGuest {
                player: 0,
                use_guest: true,
                ..
            }
    )));

    place(&mut game, 0, 0, "forest");
    until_offer_or_finished(&mut game);
    assert_eq!(offer(&game).unwrap().2, vec![goods(&[(Good::Wood, 1)])]);
    let mut declined = game.clone();
    let timing = declined.timing_observation().unwrap();
    apply(
        &mut declined,
        Command::FinishTiming {
            player: timing.player,
        },
    );
    finish(&mut declined);
    assert!(declined.legal_actions().iter().any(|command| matches!(
        command,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            ..
        }
    )));
    apply(
        &mut declined,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "clay_pit".into(),
        },
    );
    until_offer_or_finished(&mut declined);
    assert_eq!(offer(&declined).unwrap().2, vec![goods(&[(Good::Clay, 1)])]);
    choose(&mut declined, Good::Clay);
    finish(&mut declined);
    assert_eq!(
        declined.state.players[0].guest_workers[0].space.as_deref(),
        Some("clay_pit")
    );
    assert!(declined.opportunist_final_action_taken(0));

    choose(&mut game, Good::Wood);
    finish(&mut game);
    assert!(game.opportunist_final_action_taken(0));
    assert_eq!(game.state.players[0].guest_workers[0].space, None);
    assert_eq!(
        game.person_availability(0, WorkerRef::Guest { index: 0 })
            .unwrap(),
        worker_availability::WorkerAvailability::DeclinedGuestTurn
    );
    assert!(!game.legal_actions().iter().any(|command| matches!(
        command,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            ..
        }
    )));
}

#[test]
fn g_opportunist_last_action_with_only_keg_guest_can_close_or_preserve_it() {
    let mut game = fixture(&[]);
    for player in 2..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some("occupation".into()));
    }
    game.state.players[1].workers[1] = Some("occupation".into());
    game.state.players[0]
        .guest_workers
        .push(worker_availability::GuestWorker {
            timing: worker_availability::GuestPlacementTiming::AfterOrdinaryPeople,
            use_decision: worker_availability::GuestUseDecision::Undecided,
            round: game.state.round,
            space: None,
        });
    final_turn(&mut game, 0);
    place(&mut game, 0, 0, "forest");
    until_offer_or_finished(&mut game);
    assert_eq!(offer(&game).unwrap().2, vec![goods(&[(Good::Wood, 1)])]);
    let mut decline_bonus = game.clone();
    let timing = decline_bonus.timing_observation().unwrap();
    apply(
        &mut decline_bonus,
        Command::FinishTiming {
            player: timing.player,
        },
    );
    finish(&mut decline_bonus);
    assert_eq!(decline_bonus.state.current_player, Some(1));
    place(&mut decline_bonus, 1, 0, "day_laborer");
    until(&mut decline_bonus, |game| {
        game.delayed_guest_offer().is_some()
    });
    assert_eq!(decline_bonus.delayed_guest_offer(), Some((0, 0)));
    for use_guest in [false, true] {
        assert!(
            decline_bonus
                .legal_actions()
                .contains(&Command::ChooseDelayedGuest {
                    player: 0,
                    guest: 0,
                    use_guest,
                })
        );
    }
    choose(&mut game, Good::Wood);
    finish(&mut game);
    assert!(game.opportunist_final_action_taken(0));
    assert!(!game.legal_actions().iter().any(|command| matches!(
        command,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            ..
        } | Command::ChooseDelayedGuest {
            player: 0,
            guest: 0,
            use_guest: true
        }
    )));
}
