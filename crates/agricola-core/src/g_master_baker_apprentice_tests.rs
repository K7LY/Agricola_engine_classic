use super::*;
fn apprentice() -> CardId {
    CardId::try_from(108038).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("apprentice-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn activate(game: &mut Game, owner: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            owner,
            card,
            &goods(&[(Good::Food, 20), (Good::Clay, 20), (Good::Stone, 20)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}
fn fixture(space: &str) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![apprentice()], vec![], vec![], vec![], vec![]]).unwrap();
    activate(&mut game, 0, apprentice());
    activate(&mut game, 1, CardId::Fireplace2);
    let source = game
        .state
        .card_table
        .rule_source(0, apprentice())
        .unwrap()
        .physical();
    if !game.state.spaces.iter().any(|s| s.id == space) {
        game.state.spaces.push(round_space(space));
        game.state.round = game.scheduled_space_round(space).unwrap_or(1);
    }
    game.state
        .card_table
        .place_baking_marker(marked_baking::BakingActionMarker {
            source,
            space: space.into(),
        })
        .unwrap();
    game.state.players[1].inventory.insert(Good::Grain, 3);
    game.state.phase = Phase::Work;
    game.state.current_player = Some(1);
    game
}
fn advance_one(game: &mut Game) {
    let command = game.timing_observation().map_or(Command::Advance, |t| {
        t.choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map_or(Command::FinishTiming { player: t.player }, |choice| {
                Command::ChooseEffect {
                    player: t.player,
                    key: choice.key,
                }
            })
    });
    apply(game, command);
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..150 {
        if condition(game) {
            return;
        }
        advance_one(game);
    }
    panic!(
        "marked action did not reach its next decision: {:?}",
        game.legal_actions()
    );
}
fn bake_only_choice(card: CardId) -> marked_baking::MarkedActionChoice {
    marked_baking::MarkedActionChoice::Bake {
        card,
        recipe_index: bread_recipe(card),
        units: 1,
    }
}
fn choose_action(game: &mut Game, choice: marked_baking::MarkedActionChoice) {
    let space = game.state.card_table.baking_marker().unwrap().space.clone();
    apply(
        game,
        Command::Place {
            player: 1,
            worker: 0,
            space,
        },
    );
    until(game, |g| g.marked_action_observation().is_some());
    apply(game, Command::ChooseMarkedAction { player: 1, choice });
}
fn bread_recipe(card: CardId) -> usize {
    cards::card(card)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.trigger.target == cards::Target::BreadBake)
        .unwrap()
}
fn bake(game: &mut Game, units: u32) {
    bake_using(game, CardId::Fireplace2, units);
}
fn bake_using(game: &mut Game, card: CardId, units: u32) {
    if !game
        .state
        .baking
        .as_ref()
        .is_some_and(|context| context.current.operation.is_some())
    {
        apply(
            game,
            Command::BeginBake {
                player: 1,
                card,
                recipe_index: bread_recipe(card),
                units,
            },
        );
    }
    until(game, |g| {
        g.baking_observation()
            .is_some_and(|b| b.operation.is_some() && b.baked_grain == units)
    });
    apply(game, Command::FinishBake { player: 1 });
}
#[test]
fn g_master_baker_apprentice_additional_bake_receives_once_per_actual_bake() {
    let mut game = fixture("forest");
    let owner_food = game.state.players[0].inventory[&Good::Food];
    choose_action(&mut game, marked_baking::MarkedActionChoice::PrintedAndBake);
    until(&mut game, |g| g.baking_observation().is_some());
    assert_eq!(game.state.players[1].inventory[&Good::Wood], 3);
    assert!(matches!(
        game.baking_observation().unwrap().source,
        BakingSource::MarkedActionSpace { .. }
    ));
    bake(&mut game, 2);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], owner_food + 1);
    assert_eq!(game.state.players[1].inventory[&Good::Grain], 1);
    assert_eq!(game.state.lifecycle_trace.iter().filter(|e| e.boundary.is_none() && matches!(&e.result,Some(LifecycleResult::AbilityReceipt {source,..}) if source.card()==apprentice())).count(),1);
}
#[test]
fn g_master_baker_apprentice_can_bake_grain_received_by_the_printed_action() {
    let mut game = fixture("grain_seeds");
    game.state.players[1].inventory.remove(&Good::Grain);
    let food = game.state.players[0].inventory[&Good::Food];
    choose_action(&mut game, marked_baking::MarkedActionChoice::PrintedAndBake);
    until(&mut game, |g| g.baking_observation().is_some());
    assert_eq!(game.state.players[1].inventory[&Good::Grain], 1);
    bake(&mut game, 1);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 1);
    assert!(!game.state.players[1].inventory.contains_key(&Good::Grain));
}
#[test]
fn g_master_baker_apprentice_bake_only_does_not_take_goods_and_cannot_decline() {
    let mut game = fixture("forest");
    let stock = game
        .state
        .spaces
        .iter()
        .find(|s| s.id == "forest")
        .unwrap()
        .accumulation
        .clone();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "forest".into(),
        },
    );
    until(&mut game, |g| g.marked_action_observation().is_some());
    assert!(game.observe(1).unwrap().marked_action_choice.is_some());
    assert!(game.observe(0).unwrap().marked_action_choice.is_none());
    assert!(
        game.observe_state_only(0)
            .unwrap()
            .marked_action_choice
            .is_none()
    );
    apply(
        &mut game,
        Command::ChooseMarkedAction {
            player: 1,
            choice: bake_only_choice(CardId::Fireplace2),
        },
    );
    assert!(
        game.state
            .baking
            .as_ref()
            .is_some_and(|context| context.current.operation.is_some())
    );
    let before = game.clone();
    assert!(
        game.apply("decline-only-bake", Command::FinishBake { player: 1 })
            .is_err()
    );
    assert_eq!(game, before);
    bake(&mut game, 1);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), None);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == "forest")
            .unwrap()
            .accumulation,
        stock
    );
    assert!(
        game.state
            .trace
            .iter()
            .filter(|e| e.actor == 1)
            .all(|e| e.stage != Stage::GoodsTakeBody)
    );
}
#[test]
fn g_master_baker_apprentice_bake_only_allows_a_room_action_without_building_cost() {
    let mut game = fixture("build_rooms_or_stables");
    assert!(!game.has_farm_action(1, "build_rooms_or_stables"));
    assert!(game.legal_actions().contains(&Command::Place {
        player: 1,
        worker: 0,
        space: "build_rooms_or_stables".into()
    }));
    choose_action(&mut game, bake_only_choice(CardId::Fireplace2));
    bake(&mut game, 1);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[1].farm.room_count(), 2);
    assert!(
        game.state
            .trace
            .iter()
            .all(|e| e.stage != Stage::FarmBody && e.stage != Stage::PaymentBody)
    );
}
#[test]
fn g_master_baker_apprentice_bake_only_is_legal_on_unavailable_card_and_growth_actions() {
    for space in ["occupation", "family_growth_then_minor"] {
        let mut game = fixture(space);
        let placement = Command::Place {
            player: 1,
            worker: 0,
            space: space.into(),
        };
        assert!(game.legal_actions().contains(&placement));
        choose_action(&mut game, bake_only_choice(CardId::Fireplace2));
        bake(&mut game, 1);
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[1].workers.len(), 2);
        assert!(
            game.state
                .trace
                .iter()
                .all(|e| e.stage != Stage::CardBody && e.stage != Stage::FamilyGrowBody)
        );
    }
}
#[test]
fn g_master_baker_apprentice_sow_and_bake_has_two_distinct_positive_bakes() {
    let mut game = fixture("sow_and_bake");
    activate(&mut game, 1, CardId::ClayOven);
    let food = game.state.players[0].inventory[&Good::Food];
    choose_action(&mut game, marked_baking::MarkedActionChoice::PrintedAndBake);
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    bake_using(&mut game, CardId::ClayOven, 1);
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(&mut game, Command::FinishAction { player: 1 });
    until(&mut game, |g| g.baking_observation().is_some());
    bake_using(&mut game, CardId::ClayOven, 1);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    let bakes: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|e| e.operation.target == "bread-bake" && e.boundary == Some(Boundary::After))
        .collect();
    assert_eq!(bakes.len(), 2);
    assert_ne!(bakes[0].operation.event_id, bakes[1].operation.event_id);
}
#[test]
fn g_master_baker_apprentice_printed_only_and_declined_extra_bake_receive_nothing() {
    for choice in [
        marked_baking::MarkedActionChoice::Printed,
        marked_baking::MarkedActionChoice::PrintedAndBake,
    ] {
        let mut game = fixture("forest");
        let food = game.state.players[0].inventory[&Good::Food];
        choose_action(&mut game, choice);
        until(&mut game, |g| {
            g.baking_observation().is_some() || g.state.pending.is_none()
        });
        if game.baking_observation().is_some() {
            apply(&mut game, Command::FinishBake { player: 1 });
        }
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory[&Good::Food], food);
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .all(|e| e.operation.target != "bread-bake")
        );
    }
}
#[test]
fn g_master_baker_apprentice_save_retry_and_undo_include_marker_choice_and_actual_bake() {
    let mut game = fixture("forest");
    let before = game.state.clone();
    choose_action(&mut game, marked_baking::MarkedActionChoice::PrintedAndBake);
    until(&mut game, |g| g.baking_observation().is_some());
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let command = Command::BeginBake {
        player: 1,
        card: CardId::Fireplace2,
        recipe_index: bread_recipe(CardId::Fireplace2),
        units: 1,
    };
    let transition = game.apply("same-marked-bake", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("same-marked-bake", command.clone()).unwrap(),
        transition
    );
    assert_eq!(game, once);
    saved.apply("same-marked-bake", command).unwrap();
    until(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    until(&mut saved, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    assert_eq!(game, saved);
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 1 });
    assert_eq!(undone.state, before);
    apply(&mut game, Command::FinishBake { player: 1 });
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn g_master_baker_apprentice_borrowed_receipt_uses_one_physical_arrow() {
    let mut game = fixture("forest");
    game.state.card_table = CardTable::new([
        vec![apprentice()],
        vec![],
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, apprentice());
    activate(&mut game, 1, CardId::Fireplace2);
    activate(&mut game, 2, CardId::JackOfAllTrades);
    let copied = game
        .state
        .card_table
        .physical_rule_source(0, apprentice())
        .unwrap();
    game.state
        .card_table
        .place_baking_marker(marked_baking::BakingActionMarker {
            source: copied,
            space: "forest".into(),
        })
        .unwrap();
    let event_id = game.allocate_id().unwrap();
    game.state
        .card_table
        .install_occupation_lease(occupation_sources::OccupationLease {
            source: occupation_sources::BorrowedRuleSource {
                jack: game
                    .state
                    .card_table
                    .physical_rule_source(2, CardId::JackOfAllTrades)
                    .unwrap(),
                copied,
                event_id,
            },
            expiry: occupation_sources::LeaseExpiry::NextWorkTurn {
                work_phase_event_id: game.state.round_context.work_id,
                actor: 2,
            },
        })
        .unwrap();
    let food0 = game.state.players[0].inventory[&Good::Food];
    let food2 = game.state.players[2].inventory[&Good::Food];
    choose_action(&mut game, bake_only_choice(CardId::Fireplace2));
    bake(&mut game, 1);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food0 + 1);
    assert_eq!(game.state.players[2].inventory[&Good::Food], food2 + 1);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|e| e.operation.target == "bread-bake" && e.boundary == Some(Boundary::After))
            .count(),
        1
    );
    assert_eq!(
        game.state.card_table.baking_marker().unwrap().source,
        copied
    );
}
#[test]
fn g_master_baker_apprentice_source_loss_cancels_unstarted_extra_bake() {
    let mut game = fixture("forest");
    choose_action(&mut game, marked_baking::MarkedActionChoice::PrintedAndBake);
    let source = game.state.card_table.baking_marker().unwrap().source;
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, source.card, source.activation_event_id, cause)
        .unwrap();
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[1].inventory[&Good::Wood], 3);
    assert_eq!(game.state.players[1].inventory[&Good::Grain], 3);
    assert!(game.state.card_table.baking_marker().is_none());
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .all(|e| e.operation.target != "bread-bake")
    );
}
#[test]
fn g_master_baker_apprentice_stale_arrow_rejects_actual_baking_conversion_body() {
    let mut game = fixture("forest");
    choose_action(&mut game, bake_only_choice(CardId::Fireplace2));
    until(&mut game, |g| {
        matches!(
            g.state.lifecycle.front().map(|s| &s.effect),
            Some(rounds::LifecycleEffect::ConvertCard { .. })
        )
    });
    let source = game.state.card_table.baking_marker().unwrap().source;
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, source.card, source.activation_event_id, cause)
        .unwrap();
    let before = game.clone();
    assert!(
        game.apply("expired-marked-conversion", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
}
#[test]
fn g_master_baker_apprentice_own_bake_has_only_the_real_conversion_food() {
    let mut game = fixture("forest");
    activate(&mut game, 0, CardId::Fireplace3);
    game.state.players[0].inventory.insert(Good::Grain, 1);
    game.state.current_player = Some(0);
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    until(&mut game, |g| g.marked_action_observation().is_some());
    apply(
        &mut game,
        Command::ChooseMarkedAction {
            player: 0,
            choice: bake_only_choice(CardId::Fireplace3),
        },
    );
    until(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    apply(&mut game, Command::FinishBake { player: 0 });
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    assert!(game.state.lifecycle_trace.iter().all(|e|!matches!(&e.result,Some(LifecycleResult::AbilityReceipt {source,..}) if source.card()==apprentice())));
}
#[test]
fn g_master_baker_apprentice_card_granted_bake_does_not_use_the_arrow() {
    let mut game = fixture("forest");
    let food = game.state.players[0].inventory[&Good::Food];
    let operation = game.operation("card-play", None).unwrap();
    game.offer_oven_bake(1, CardId::ClayOven, operation, None)
        .unwrap();
    bake(&mut game, 1);
    until(&mut game, |g| {
        g.state.baking.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food);
}
fn normal_step(game: &mut Game) {
    if game.timing_observation().is_some() {
        advance_one(game);
        return;
    }
    let actions = game.legal_actions();
    let command = if let Some(marker) = game.baking_marker_observation() {
        assert!(!marker.spaces.contains(&"family_growth_without_room".into()));
        Command::ChooseBakingMarker {
            player: marker.player,
            source_card: marker.source_card,
            space: "day_laborer".into(),
        }
    } else if let Some(offer) = game.marked_action_observation() {
        Command::ChooseMarkedAction {
            player: offer.player,
            choice: marked_baking::MarkedActionChoice::PrintedAndBake,
        }
    } else if let Some(offer) = game.baking_observation() {
        if matches!(offer.source, BakingSource::MarkedActionSpace { .. })
            && offer.operation.is_none()
        {
            Command::BeginBake {
                player: offer.player,
                card: CardId::Fireplace2,
                recipe_index: bread_recipe(CardId::Fireplace2),
                units: 1,
            }
        } else {
            Command::FinishBake {
                player: offer.player,
            }
        }
    } else if game
        .state
        .pending
        .as_ref()
        .is_some_and(|p| p.stage == Stage::ActionChoice && game.state.lifecycle.is_empty())
    {
        let player = game.state.pending.as_ref().unwrap().player;
        if game.state.pending.as_ref().unwrap().space == "p5_build_room_or_traveling_players" {
            Command::ChooseTravelingPlayers { player }
        } else if actions.contains(&Command::FinishAction { player }) {
            Command::FinishAction { player }
        } else if let Some(choice) = actions
            .iter()
            .find(|c| matches!(c, Command::ChooseFarm { .. }))
            .cloned()
        {
            choice
        } else {
            Command::ChooseCard {
                player,
                card: if player == 0 {
                    apprentice()
                } else {
                    CardId::Fireplace2
                },
                cost: CostChoice::Resources,
            }
        }
    } else if game.state.phase == Phase::Work
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
    {
        let player = game.state.current_player.unwrap();
        let actor = &game.state.players[player];
        let wanted = if player == 0
            && game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&apprentice())
        {
            Some("occupation")
        } else if player == 1
            && !game
                .state
                .card_table
                .active_owned(1)
                .unwrap()
                .contains(&CardId::Fireplace2)
        {
            Some(
                if actor.inventory.get(&Good::Clay).copied().unwrap_or(0) >= 2 {
                    "major_or_minor"
                } else {
                    "p5_clay_3"
                },
            )
        } else if player == 1 && actor.inventory.get(&Good::Grain).copied().unwrap_or(0) > 0 {
            Some("day_laborer")
        } else if player == 1 {
            Some("grain_seeds")
        } else {
            None
        };
        wanted.and_then(|space|actions.iter().find(|c|matches!(c,Command::Place {space:actual,..} if actual==space))).cloned()
            .or_else(||actions.iter().find(|c|matches!(c,Command::Place {space,..} if ["forest","p5_wood_4","p5_clay_3","p5_build_room_or_traveling_players","starting_player","plow_field","reed_bank","p5_reed_stone_wood","clay_pit","fishing"].contains(&space.as_str()))).cloned()).unwrap_or_else(||panic!("short normal setup has a resource action: round={}, player={player}, legal={actions:?}",game.state.round))
    } else {
        Command::Advance
    };
    apply(game, command);
}
#[test]
fn g_master_baker_apprentice_short_normal_deal_actual_extra_bake_and_public_replay() {
    let seed = (0..2000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&apprentice())
                && Game::with_decks(seed, 0, vec![Deck::G])
                    .unwrap()
                    .round_order[0]
                    == "major_or_minor"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
    for _ in 0..1200 {
        if game.baking_observation().is_some_and(|b| {
            matches!(b.source, BakingSource::MarkedActionSpace { .. }) && b.operation.is_none()
        }) {
            break;
        }
        assert!(game.state.round <= 3);
        normal_step(&mut game);
    }
    assert!(game.baking_observation().is_some());
    let before = game.state.clone();
    let owner_food = game.state.players[0].inventory[&Good::Food];
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let command = Command::BeginBake {
        player: 1,
        card: CardId::Fireplace2,
        recipe_index: bread_recipe(CardId::Fireplace2),
        units: 1,
    };
    let accepted = game.apply("normal-marked-bake", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-marked-bake", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    saved.apply("normal-marked-bake", command).unwrap();
    until(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    until(&mut saved, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    assert_eq!(game, saved);
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 1 });
    // Undo returns to the real placement checkpoint, before its base Food receipt.
    assert!(undone.state.pending.is_none());
    assert_eq!(undone.state.players[1].workers[1], None);
    assert!(before.pending.is_some());
    apply(&mut game, Command::FinishBake { player: 1 });
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], owner_food + 1);
    game.validate().unwrap();
    for _ in 0..300 {
        if !game.automatic_advance_available() {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(game.state.round <= 3);
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "public replay stops at the same next real decision"
    );
}

#[test]
fn g_master_baker_apprentice_resumes_after_baking_field_and_nested_master_baker() {
    let mut game = fixture("starting_player");
    game.state.card_table = CardTable::new([
        vec![apprentice(), CardId::MasterBaker],
        vec![
            CardId::Woodcutter,
            CardId::ClayWorker,
            CardId::BakingField,
            CardId::Almanac,
        ],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, apprentice());
    activate(&mut game, 0, CardId::MasterBaker);
    activate(&mut game, 0, CardId::Fireplace3);
    activate(&mut game, 1, CardId::Woodcutter);
    activate(&mut game, 1, CardId::ClayWorker);
    activate(&mut game, 1, CardId::Fireplace2);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            1,
            CardId::BakingField,
            &Inventory::new(),
            CostChoice::Resources,
            game.card_play_conditions(1, Some(0)),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(1);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    let field = game
        .state
        .card_table
        .rule_source(1, CardId::BakingField)
        .unwrap();
    game.state.players[1]
        .card_crops
        .sow(field, 0, farm::Crop::Grain, 0)
        .unwrap();
    let arrow = game
        .state
        .card_table
        .physical_rule_source(0, apprentice())
        .unwrap();
    game.state
        .card_table
        .place_baking_marker(marked_baking::BakingActionMarker {
            source: arrow,
            space: "starting_player".into(),
        })
        .unwrap();
    game.state.players[0].inventory.insert(Good::Grain, 1);
    game.state.players[1].inventory = goods(&[(Good::Wood, 1), (Good::Stone, 1), (Good::Grain, 1)]);
    let owner_food = game.state.players[0].inventory[&Good::Food];

    choose_action(&mut game, marked_baking::MarkedActionChoice::PrintedAndBake);
    let play = Command::ChooseCard {
        player: 1,
        card: CardId::Almanac,
        cost: CostChoice::Resources,
    };
    until(&mut game, |g| g.legal_actions().contains(&play));
    apply(&mut game, play);
    until(&mut game, |g| g.baking_observation().is_some());
    assert!(matches!(
        game.baking_observation().unwrap().source,
        BakingSource::CropReceipt { grain: 1, .. }
    ));
    assert_eq!(game.forced_baking_remaining(1), Some(1));
    apply(
        &mut game,
        Command::ConvertCard {
            player: 1,
            card: CardId::Fireplace2,
            recipe_index: bread_recipe(CardId::Fireplace2),
            units: 1,
        },
    );
    until(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    apply(&mut game, Command::FinishBake { player: 1 });
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::MasterBaker)
        })
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], owner_food);
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::MasterBaker)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.player == 0)
    });
    apply(
        &mut game,
        Command::BeginBake {
            player: 0,
            card: CardId::Fireplace3,
            recipe_index: bread_recipe(CardId::Fireplace3),
            units: 1,
        },
    );
    until(&mut game, |g| {
        g.baking_observation()
            .is_some_and(|b| b.player == 0 && b.baked_grain == 1)
    });
    apply(&mut game, Command::FinishBake { player: 0 });
    until(&mut game, |g| {
        g.baking_observation().is_some_and(|b| {
            b.player == 1
                && matches!(b.source, BakingSource::MarkedActionSpace { .. })
                && b.operation.is_none()
        })
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], owner_food + 2);
    bake(&mut game, 1);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], owner_food + 3);
}
