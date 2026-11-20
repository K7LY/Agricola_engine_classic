//! Nested baking uses real conversion and ability lifecycles over controlled card setup.
use super::*;

fn apply(game: &mut Game, command: Command) {
    let summary = format!("{command:?}");
    game.apply(&format!("g-baking-{}", game.ledger.len()), command)
        .unwrap_or_else(|error| panic!("{summary}: {error}"));
}

fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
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
                    |choice| Command::ChooseEffect {
                        player: timing.player,
                        key: choice.key,
                    },
                )
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded nested baking continuation");
}

fn fixture(
    owned: [Vec<CardId>; PLAYER_COUNT],
    unplayed: [Vec<CardId>; PLAYER_COUNT],
    grain: u32,
    vegetables: u32,
) -> Game {
    let mut game = Game::new(781, 0).unwrap();
    let hands = std::array::from_fn(|player| {
        owned[player]
            .iter()
            .copied()
            .filter(|&card| cards::metadata(card).kind != cards::CardKind::MajorImprovement)
            .chain(unplayed[player].iter().copied())
            .collect()
    });
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 10),
            (Good::Clay, 10),
            (Good::Stone, 10),
            (Good::Wood, 10),
            (Good::Reed, 10),
        ]);
    }
    game.state.players[0].inventory.insert(Good::Grain, grain);
    game.state.players[0]
        .inventory
        .insert(Good::Vegetable, vegetables);
    for (owner, cards) in owned.into_iter().enumerate() {
        for card in cards {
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
    }
    game
}

fn cake_fixture(grain: u32, vegetables: u32) -> Game {
    fixture(
        [
            vec![CardId::CarrotCakeBaker, CardId::ClayOven],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        std::array::from_fn(|_| vec![]),
        grain,
        vegetables,
    )
}

fn start_sow_and_bake(game: &mut Game) {
    crate::schedule_round_space_for_test(game, "sow_and_bake");
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    until(game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::BeginBake {
                    card: CardId::ClayOven,
                    units: 1,
                    ..
                }
            )
        })
    });
}

fn begin(game: &mut Game, player: usize, card: CardId) -> baking::BakingObservation {
    apply(
        game,
        Command::BeginBake {
            player,
            card,
            recipe_index: 0,
            units: 1,
        },
    );
    until(game, |game| {
        game.baking_observation()
            .is_some_and(|bake| bake.player == player && bake.baked_grain == 1)
    });
    game.baking_observation().unwrap()
}

fn active_parent_bake() -> Game {
    let mut game = cake_fixture(3, 1);
    start_sow_and_bake(&mut game);
    begin(&mut game, 0, CardId::ClayOven);
    game
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn choose(game: &mut Game, card: CardId) {
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == card)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == card)
        .unwrap()
        .key;
    apply(
        game,
        Command::ChooseEffect {
            player: timing.player,
            key,
        },
    );
}

fn offer_from(game: &Game, card: CardId) -> bool {
    game.baking_observation()
        .is_some_and(|bake| bake.source == baking::BakingSource::Card { card })
}

fn carrot_child(game: &mut Game) {
    apply(
        game,
        Command::ConvertCard {
            player: 0,
            card: CardId::CarrotCakeBaker,
            recipe_index: 0,
            units: 1,
        },
    );
    choose(game, CardId::CarrotCakeBaker);
    until(game, |game| offer_from(game, CardId::CarrotCakeBaker));
}

fn snapshot(game: &Game) -> Game {
    let encoded = serde_json::to_vec(game).unwrap();
    let restored: Game = serde_json::from_slice(&encoded).unwrap();
    assert!(
        restored == *game,
        "snapshot changed the complete baking game"
    );
    let raw = serde_json::to_vec(&game.state).unwrap();
    let restored_state: State = serde_json::from_slice(&raw).unwrap();
    assert!(restored_state == game.state, "snapshot changed raw State");
    restored
}

fn completed_bakes(
    game: &Game,
) -> Vec<(u64, baking::BakingSource, u32, Vec<baking::BakedConversion>)> {
    game.state
        .lifecycle_trace
        .iter()
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::Baking {
                source,
                grain,
                conversions,
            }) if entry.boundary == Some(Boundary::After) => Some((
                entry.operation.event_id,
                source.clone(),
                *grain,
                conversions.clone(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn g_baking_carrot_vegetable_conversion_can_open_child_while_parent_awaits_bake() {
    let mut game = active_parent_bake();
    let parent = game.baking_observation().unwrap();
    assert!(parent.operation.is_some());
    assert_eq!(parent.baked_grain, 1);
    assert_eq!(parent.conversions.len(), 1);
    let command = Command::ConvertCard {
        player: 0,
        card: CardId::CarrotCakeBaker,
        recipe_index: 0,
        units: 1,
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::CarrotCakeBaker)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::CarrotCakeBaker)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        game.baking_observation().is_some_and(|bake| {
            bake.source
                == baking::BakingSource::Card {
                    card: CardId::CarrotCakeBaker,
                }
        })
    });
    let child = game.baking_observation().unwrap();
    assert!(child.may_decline);
    assert_eq!(child.baked_grain, 0);
    assert_ne!(child.cause, parent.cause);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 17);
}

#[test]
fn g_baking_child_finish_or_decline_restores_parent_quota_and_remaining_sow() {
    for decline in [true, false] {
        let mut game = cake_fixture(3, 1);
        let cell = game.state.players[0].farm.legal_field_cells()[0];
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0;
        start_sow_and_bake(&mut game);
        let parent = begin(&mut game, 0, CardId::ClayOven);
        let progress = game.state.pending.as_ref().unwrap().progress.clone();
        if decline {
            apply(
                &mut game,
                Command::ConvertRaw {
                    player: 0,
                    good: Good::Vegetable,
                    amount: 1,
                },
            );
            choose(&mut game, CardId::CarrotCakeBaker);
            until(&mut game, |game| offer_from(game, CardId::CarrotCakeBaker));
        } else {
            carrot_child(&mut game);
        }
        let child = if decline {
            None
        } else {
            Some(begin(&mut game, 0, CardId::ClayOven))
        };
        let mut restored = snapshot(&game);
        let reply = game
            .apply("finish-nested-bake", Command::FinishBake { player: 0 })
            .unwrap();
        let once = game.clone();
        assert_eq!(
            game.apply("finish-nested-bake", Command::FinishBake { player: 0 })
                .unwrap(),
            reply
        );
        assert!(game == once, "nested FinishBake retry changed the game");
        assert_eq!(
            restored
                .apply("finish-nested-bake", Command::FinishBake { player: 0 })
                .unwrap(),
            reply
        );
        until(&mut game, |game| {
            game.baking_observation().as_ref() == Some(&parent)
        });
        until(&mut restored, |game| {
            game.baking_observation().as_ref() == Some(&parent)
        });
        assert!(game == restored, "saved child completion changed the game");
        assert_eq!(game.state.pending.as_ref().unwrap().progress, progress);
        let extra = Command::ConvertCard {
            player: 0,
            card: CardId::ClayOven,
            recipe_index: 0,
            units: 1,
        };
        assert!(!game.legal_actions().contains(&extra));
        let before = game.clone();
        assert!(game.apply("parent-oven-quota", extra).is_err());
        assert!(
            game == before,
            "exhausted parent quota rejection changed the game"
        );
        apply(&mut game, Command::FinishBake { player: 0 });
        until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        assert!(!game.state.pending.as_ref().unwrap().progress.may_bake());
        let sow = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(command,
            Command::ChooseFarm { plan: farm::FarmPlan::Sow { plantings }, .. }
                if plantings.len() == 1 && plantings[0].crop == farm::Crop::Grain)
            })
            .unwrap();
        apply(&mut game, sow);
        until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        assert_eq!(
            game.state.players[0].farm.crops().get(&Good::Grain),
            Some(&3)
        );
        assert_eq!(
            game.state.pending.as_ref().unwrap().progress,
            compound_actions::ActionProgress::SowAndBake {
                sown: true,
                baked: true
            }
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            u32::from(decline)
        );
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            if decline { 16 } else { 22 }
        );
        let bakes = completed_bakes(&game);
        assert_eq!(bakes.len(), if decline { 1 } else { 2 });
        assert!(bakes.contains(&(
            parent.operation.unwrap().event_id,
            parent.source,
            1,
            parent.conversions
        )));
        if let Some(child) = child {
            assert!(bakes.contains(&(
                child.operation.unwrap().event_id,
                child.source,
                1,
                child.conversions
            )));
        }
        apply(&mut game, Command::FinishAction { player: 0 });
        until(&mut game, settled);
    }
}

#[test]
fn g_baking_foreign_master_baker_responds_to_child_then_restores_the_original_player() {
    let mut game = fixture(
        [
            vec![CardId::CarrotCakeBaker, CardId::ClayOven],
            vec![CardId::MasterBaker, CardId::StoneOven],
            vec![],
            vec![],
            vec![],
        ],
        std::array::from_fn(|_| vec![]),
        3,
        1,
    );
    game.state.players[1].inventory.insert(Good::Grain, 2);
    start_sow_and_bake(&mut game);
    let parent = begin(&mut game, 0, CardId::ClayOven);
    carrot_child(&mut game);
    let child = begin(&mut game, 0, CardId::ClayOven);
    apply(&mut game, Command::FinishBake { player: 0 });
    choose(&mut game, CardId::MasterBaker);
    until(&mut game, |game| offer_from(game, CardId::MasterBaker));
    let foreign = game.baking_observation().unwrap();
    assert_eq!(foreign.player, 1);
    assert_eq!(
        foreign.cause.event_id,
        child.operation.as_ref().unwrap().event_id
    );
    let foreign_bake = begin(&mut game, 1, CardId::StoneOven);
    apply(&mut game, Command::FinishBake { player: 1 });
    until(&mut game, |game| {
        game.baking_observation().as_ref() == Some(&parent)
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 22);
    assert_eq!(game.state.players[1].inventory[&Good::Food], 14);
    apply(&mut game, Command::FinishBake { player: 0 });
    choose(&mut game, CardId::MasterBaker);
    until(&mut game, |game| offer_from(game, CardId::MasterBaker));
    assert_eq!(
        game.baking_observation().unwrap().cause.event_id,
        parent.operation.as_ref().unwrap().event_id
    );
    apply(&mut game, Command::FinishBake { player: 1 });
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    assert!(game.baking_observation().is_none());
    assert!(!game.state.pending.as_ref().unwrap().progress.may_bake());
    let bakes = completed_bakes(&game);
    assert_eq!(bakes.len(), 3);
    assert!(bakes.contains(&(
        foreign_bake.operation.unwrap().event_id,
        foreign_bake.source,
        1,
        foreign_bake.conversions
    )));
    assert_eq!(game.state.players[1].inventory.get(&Good::Grain), Some(&1));
}

#[test]
fn g_baking_mixed_grain_and_vegetable_batch_opens_one_child_and_keeps_bread_receipt_scoped() {
    let mut game = cake_fixture(3, 2);
    start_sow_and_bake(&mut game);
    apply(
        &mut game,
        Command::BeginBakeBatch {
            player: 0,
            selections: vec![
                CardConversionSelection {
                    card: CardId::ClayOven,
                    recipe_index: 0,
                    units: 1,
                },
                CardConversionSelection {
                    card: CardId::CarrotCakeBaker,
                    recipe_index: 0,
                    units: 2,
                },
            ],
        },
    );
    choose(&mut game, CardId::CarrotCakeBaker);
    until(&mut game, |game| offer_from(game, CardId::CarrotCakeBaker));
    apply(&mut game, Command::FinishBake { player: 0 });
    until(&mut game, |game| {
        game.baking_observation().is_some_and(|bake| {
            bake.operation.is_some()
                && bake.source
                    == baking::BakingSource::ActionSpace {
                        space: "sow_and_bake".into(),
                    }
        })
    });
    let parent = game.baking_observation().unwrap();
    assert_eq!(parent.baked_grain, 1);
    assert_eq!(parent.conversions.len(), 1);
    assert!(matches!(
        parent.conversions[0].equipment,
        BakingEquipment::Card {
            card: CardId::ClayOven,
            ..
        }
    ));
    assert_eq!(game.state.players[0].inventory[&Good::Food], 19);
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    apply(&mut game, Command::FinishBake { player: 0 });
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    assert_eq!(
        completed_bakes(&game),
        vec![(
            parent.operation.unwrap().event_id,
            parent.source,
            1,
            parent.conversions
        )]
    );
}

#[test]
fn g_baking_vegetable_without_food_cannot_borrow_a_sibling_grain_food_contribution() {
    let mut game = fixture(
        [
            vec![
                CardId::CarrotCakeBaker,
                CardId::SeedMaster,
                CardId::Windmill,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        std::array::from_fn(|_| vec![]),
        1,
        1,
    );
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::ConvertCardBatch {
            player: 0,
            selections: vec![
                CardConversionSelection {
                    card: CardId::SeedMaster,
                    recipe_index: 1,
                    units: 1,
                },
                CardConversionSelection {
                    card: CardId::Windmill,
                    recipe_index: 0,
                    units: 1,
                },
            ],
        },
    );
    for _ in 0..100 {
        assert!(!game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::CarrotCakeBaker)
        }));
        assert!(!offer_from(&game, CardId::CarrotCakeBaker));
        if settled(&game) {
            break;
        }
        let command = game.recommend().unwrap_or(Command::Advance);
        apply(&mut game, command);
    }
    assert!(settled(&game));
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert!(completed_bakes(&game).is_empty());
}

#[test]
fn g_baking_eighty_real_nested_opportunities_roundtrip_and_restore_in_reverse_order() {
    let mut game = cake_fixture(81, 80);
    start_sow_and_bake(&mut game);
    let mut parents = vec![begin(&mut game, 0, CardId::ClayOven)];
    for _ in 0..80 {
        carrot_child(&mut game);
        parents.push(begin(&mut game, 0, CardId::ClayOven));
        game = snapshot(&game);
    }
    assert_eq!(game.state.players[0].inventory[&Good::Food], 575);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    while let Some(current) = parents.pop() {
        assert_eq!(game.baking_observation().as_ref(), Some(&current));
        apply(&mut game, Command::FinishBake { player: 0 });
        if let Some(parent) = parents.last() {
            until(&mut game, |game| {
                game.baking_observation().as_ref() == Some(parent)
            });
        } else {
            until(&mut game, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            });
        }
        game = snapshot(&game);
    }
    assert!(game.baking_observation().is_none());
    assert!(!game.state.pending.as_ref().unwrap().progress.may_bake());
    let bakes = completed_bakes(&game);
    assert_eq!(bakes.len(), 81);
    assert_eq!(
        bakes
            .iter()
            .map(|entry| entry.0)
            .collect::<BTreeSet<_>>()
            .len(),
        81
    );
    assert!(bakes.iter().all(|entry| entry.2 == 1 && entry.3.len() == 1));
}

#[test]
fn g_baking_daughter_hand_offer_requires_another_players_actual_baker_or_master_baker() {
    for (actor, played, eligible) in [
        (0, CardId::Baker, false),
        (1, CardId::BreadSeller, false),
        (1, CardId::Baker, true),
        (1, CardId::MasterBaker, true),
    ] {
        let mut unplayed: [Vec<CardId>; PLAYER_COUNT] = std::array::from_fn(|_| vec![]);
        unplayed[0].push(CardId::BakersDaughter);
        unplayed[actor].push(played);
        let mut game = fixture(std::array::from_fn(|_| vec![]), unplayed, 0, 0);
        if actor != 0 {
            game.state.players[0].inventory.clear();
        }
        game.state.current_player = Some(actor);
        apply(
            &mut game,
            Command::Place {
                player: actor,
                worker: 0,
                space: "occupation".into(),
            },
        );
        until(&mut game, |game| {
            game.legal_actions().iter().any(|command| {
                matches!(command,
            Command::ChooseCard { card, .. } if *card == played)
            })
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: actor,
                card: played,
                cost: CostChoice::Resources,
            },
        );
        until(&mut game, |game| {
            settled(game)
                || game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::BakersDaughter)
                })
        });
        if eligible {
            let timing = game.timing_observation().unwrap();
            assert_eq!(timing.player, 0);
            let choice = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::BakersDaughter)
                .unwrap();
            assert!(matches!(
                choice.key,
                abilities::BoundaryKey::HandAbility { .. }
            ));
            apply(
                &mut game,
                Command::ChooseEffect {
                    player: 0,
                    key: choice.key,
                },
            );
            until(&mut game, |game| {
                game.legal_actions().iter().any(|command| {
                    matches!(
                        command,
                        Command::ChooseCard {
                            card: CardId::BakersDaughter,
                            ..
                        }
                    )
                })
            });
            apply(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card: CardId::BakersDaughter,
                    cost: CostChoice::Resources,
                },
            );
            until(&mut game, |game| offer_from(game, CardId::BakersDaughter));
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                0
            );
            assert!(game.baking_observation().unwrap().may_decline);
            apply(&mut game, Command::FinishBake { player: 0 });
            until(&mut game, settled);
            assert!(
                game.state
                    .card_table
                    .active_owned(0)
                    .unwrap()
                    .contains(&CardId::BakersDaughter)
            );
            assert!(
                !game
                    .state
                    .card_table
                    .hand(0)
                    .unwrap()
                    .contains(&CardId::BakersDaughter)
            );
        } else {
            assert!(settled(&game));
            assert!(
                game.state
                    .card_table
                    .hand(0)
                    .unwrap()
                    .contains(&CardId::BakersDaughter)
            );
        }
    }
}

fn assert_replay(game: &Game) {
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "replay changed raw State"
    );
    assert!(
        replay.record() == record,
        "replay changed the complete public record"
    );
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        let mut rebuilt = replay.game().observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        rebuilt.undo_available_for = None;
        rebuilt.undo_barrier_warning = None;
        assert!(
            serde_json::to_value(live).unwrap() == serde_json::to_value(rebuilt).unwrap(),
            "viewer {viewer}: replay changed the complete observation"
        );
    }
}

#[test]
fn g_baking_natural_eg_paid_daughter_and_cake_play_save_retry_strict_replay_before_real_undo() {
    for played in [CardId::BakersDaughter, CardId::CarrotCakeBaker] {
        let seed = (0..1000)
            .find(|&seed| {
                setup::deal_cards_from_pool(seed, &[Deck::E, Deck::G], None)
                    .unwrap()
                    .hands[0]
                    .contains(&played)
            })
            .unwrap();
        let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::G]).unwrap();
        let before = game.state.clone();
        let food = game.state.players[0].inventory[&Good::Food];
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "p5_occupation_or_family_growth".into(),
            },
        );
        until(&mut game, |game| {
            game.legal_actions().iter().any(|command| {
                matches!(command,
            Command::ChooseCard { card, .. } if *card == played)
            })
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: played,
                cost: CostChoice::Resources,
            },
        );
        until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardBody)
                && game.state.lifecycle.is_empty()
        });
        let mut restored = snapshot(&game);
        let receipt = game
            .apply("natural-baking-card-body", Command::Advance)
            .unwrap();
        let once = game.clone();
        assert_eq!(
            game.apply("natural-baking-card-body", Command::Advance)
                .unwrap(),
            receipt
        );
        assert!(game == once, "CardBody retry changed the complete game");
        assert_eq!(
            restored
                .apply("natural-baking-card-body", Command::Advance)
                .unwrap(),
            receipt
        );
        until(&mut game, settled);
        until(&mut restored, settled);
        assert!(
            game == restored,
            "natural saved continuation changed the game"
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1);
        assert!(
            game.state
                .card_table
                .active_owned(0)
                .unwrap()
                .contains(&played)
        );
        assert!(completed_bakes(&game).is_empty());
        game.validate().unwrap();
        assert_replay(&game);
        apply(&mut game, Command::Undo { player: 0 });
        assert!(
            game.state == before,
            "real Undo changed pre-placement State"
        );
    }
}

#[test]
fn g_baking_real_jack_cake_uses_borrower_conversion_and_expires_before_next_raw_vegetable() {
    let mut game = fixture(
        [
            vec![CardId::JackOfAllTrades, CardId::ClayOven],
            vec![],
            vec![CardId::CarrotCakeBaker],
            vec![],
            vec![],
        ],
        std::array::from_fn(|_| vec![]),
        1,
        2,
    );
    let physical_inventory = game.state.players[2].inventory.clone();
    let jack = game
        .state
        .card_table
        .rule_source(0, CardId::JackOfAllTrades)
        .unwrap();
    let borrow = Command::ChooseEffectOption {
        player: 0,
        key: jack.boundary_key(0),
        option: rule_actions::EffectOption::BorrowOccupation {
            owner: 2,
            card: CardId::CarrotCakeBaker,
        },
    };
    assert!(game.during_ability_choices().contains(&borrow));
    apply(&mut game, borrow);
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_some()
            && game.state.lifecycle.is_empty()
            && game.timing_observation().is_none()
    });
    let lease = game.state.card_table.occupation_lease().unwrap();
    assert_eq!(
        lease.expiry,
        occupation_sources::LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 0
        }
    );
    assert_eq!(
        lease.source.copied,
        game.state
            .card_table
            .physical_rule_source(2, CardId::CarrotCakeBaker)
            .unwrap()
    );
    assert_eq!(lease.rule_source().user(), 0);
    assert_eq!(lease.rule_source().stock(), jack.physical());
    assert_eq!(game.state.players[0].inventory[&Good::Food], 9);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::CarrotCakeBaker,
            recipe_index: 0,
            units: 1,
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::CarrotCakeBaker)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::CarrotCakeBaker)
        .unwrap();
    assert_eq!(choice.key, lease.rule_source().boundary_key(0));
    assert_eq!(
        choice.source_activation_event_id,
        Some(lease.source.copied.activation_event_id)
    );
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    until(&mut game, |game| offer_from(game, CardId::CarrotCakeBaker));
    assert_eq!(game.baking_observation().unwrap().player, 0);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 11);
    game = snapshot(&game);
    apply(&mut game, Command::FinishBake { player: 0 });
    until(&mut game, settled);
    assert_eq!(game.state.players[2].inventory, physical_inventory);
    assert_eq!(game.state.card_table.occupation_lease(), Some(lease));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    until(&mut game, settled);
    assert!(game.state.card_table.occupation_lease().is_none());
    assert!(!game.state.card_table.rule_source_live(lease.rule_source()));
    until(&mut game, |game| {
        settled(game) && game.state.current_player == Some(0)
    });
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::ConvertRaw {
            player: 0,
            good: Good::Vegetable,
            amount: 1,
        },
    );
    for _ in 0..100 {
        assert!(!game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::CarrotCakeBaker)
        }));
        assert!(!offer_from(&game, CardId::CarrotCakeBaker));
        if settled(&game) {
            break;
        }
        let command = game.recommend().unwrap_or(Command::Advance);
        apply(&mut game, command);
    }
    assert!(settled(&game));
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 1);
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    for good in [Good::Food, Good::Vegetable] {
        assert_eq!(
            game.state.players[2].inventory.get(&good),
            physical_inventory.get(&good)
        );
    }
    assert_eq!(game.state.players[2].workers[0].as_deref(), Some("forest"));
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.actor == 2
                && entry.space == "forest"
                && entry.stage == Stage::GoodsTakeBody)
            .count(),
        1
    );
    assert!(completed_bakes(&game).is_empty());
}

#[test]
fn g_baking_actual_daughter_on_play_unbegun_parent_survives_child_finish_or_decline() {
    for decline_child in [true, false] {
        let mut game = fixture(
            [
                vec![CardId::CarrotCakeBaker, CardId::ClayOven],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            [vec![CardId::BakersDaughter], vec![], vec![], vec![], vec![]],
            3,
            1,
        );
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        until(&mut game, |game| {
            game.legal_actions().iter().any(|command| {
                matches!(
                    command,
                    Command::ChooseCard {
                        card: CardId::BakersDaughter,
                        ..
                    }
                )
            })
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::BakersDaughter,
                cost: CostChoice::Resources,
            },
        );
        until(&mut game, |game| offer_from(game, CardId::BakersDaughter));
        let parent = game.baking_observation().unwrap();
        assert!(parent.may_decline);
        assert!(parent.operation.is_none());
        assert_eq!(parent.baked_grain, 0);
        assert!(parent.conversions.is_empty());
        assert_eq!(game.state.players[0].inventory[&Good::Food], 9);
        carrot_child(&mut game);
        let child = if decline_child {
            None
        } else {
            Some(begin(&mut game, 0, CardId::ClayOven))
        };
        game = snapshot(&game);
        apply(&mut game, Command::FinishBake { player: 0 });
        until(&mut game, |game| {
            game.baking_observation().as_ref() == Some(&parent)
        });
        game = snapshot(&game);
        assert!(game.baking_observation().unwrap().may_decline);
        let actual = if decline_child {
            let begun_parent = begin(&mut game, 0, CardId::ClayOven);
            assert_eq!(begun_parent.source, parent.source);
            assert_eq!(begun_parent.cause, parent.cause);
            begun_parent
        } else {
            child.unwrap()
        };
        apply(&mut game, Command::FinishBake { player: 0 });
        until(&mut game, settled);
        assert!(game.baking_observation().is_none());
        assert_eq!(game.state.players[0].inventory[&Good::Food], 16);
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&2));
        assert!(
            !game.state.players[0]
                .inventory
                .contains_key(&Good::Vegetable)
        );
        assert_eq!(
            completed_bakes(&game),
            vec![(
                actual.operation.unwrap().event_id,
                actual.source,
                1,
                actual.conversions
            )]
        );
        assert!(
            game.state
                .card_table
                .active_owned(0)
                .unwrap()
                .contains(&CardId::BakersDaughter)
        );
    }
}
