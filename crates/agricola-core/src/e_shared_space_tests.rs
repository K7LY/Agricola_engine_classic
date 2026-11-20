use super::*;

#[test]
fn e_shared_action_spaces_classic_printed_rules_are_complete() {
    for (numeric, modifier) in [
        (101159, "occupied_action_spaces"),
        (101163, "occupied_action_spaces"),
        (101164, "additional_action_space"),
    ] {
        let id = CardId::try_from(numeric).unwrap();
        let definition = cards::card(id).expect("classic occupation definition");
        assert_eq!(definition.kind, cards::CardKind::Occupation);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        assert_eq!(cards::metadata(id).min_players, Some(4));
        let value = serde_json::to_value(&definition).unwrap();
        assert!(
            value["modifiers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule.get(modifier).is_some())
        );
    }
}

fn fixture(owned: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table =
        CardTable::new([owned.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
    for &card in owned {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Food, 10)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game
}

#[test]
fn e_shared_action_spaces_field_warden_allows_only_other_occupants_in_three_spaces() {
    for id in ["vegetable", "plow_field", "plow_and_sow"] {
        let mut game = fixture(&[CardId::FieldWarden]);
        if game.scheduled_space_round(id).is_some() {
            crate::schedule_round_space_for_test(&mut game, id);
        }
        if !game.state.spaces.iter().any(|s| s.id == id) {
            game.state.spaces.push(round_space(id));
        }
        game.state.players[1].workers[0] = Some(id.into());
        let place = Command::Place {
            player: 0,
            worker: 0,
            space: id.into(),
        };
        assert!(
            game.legal_actions().contains(&place),
            "Field Warden can enter {id}"
        );
        game.apply("enter-occupied", place).unwrap();
        crate::e_crop_tests::drive(&mut game, |g| g.state.players[0].workers[0].is_some());
        let view = serde_json::to_value(game.observe(0).unwrap()).unwrap();
        let shown = view["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .unwrap();
        assert_eq!(shown["occupants"].as_array().unwrap().len(), 2);
        game.state.pending = None;
        game.state.lifecycle.clear();
        game.state.current_player = Some(0);
        let duplicate = Command::Place {
            player: 0,
            worker: 1,
            space: id.into(),
        };
        assert!(!game.legal_actions().contains(&duplicate));
        let before = game.clone();
        assert!(game.apply("self-duplicate", duplicate).is_err());
        assert_eq!(game, before);
        game.state.current_player = Some(2);
        let other = Command::Place {
            player: 2,
            worker: 0,
            space: id.into(),
        };
        let before = game.clone();
        assert!(game.apply("unpermitted-occupant", other).is_err());
        assert_eq!(game, before);
    }
    let mut game = fixture(&[CardId::FieldWarden]);
    game.state.players[1].workers[0] = Some("forest".into());
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|c| matches!(c, Command::Place { space, .. } if space == "forest"))
    );
}

#[test]
fn e_shared_action_spaces_head_keeps_alternative_branches_and_prices() {
    for id in [
        "build_rooms_or_stables",
        "p5_build_room_or_traveling_players",
        "family_growth_then_minor",
        "family_growth_without_room",
        "p5_occupation_or_family_growth",
    ] {
        let mut game = fixture(&[CardId::HeadOfTheFamily]);
        if game.scheduled_space_round(id).is_some() {
            crate::schedule_round_space_for_test(&mut game, id);
        }
        game.state.card_table = CardTable::new([
            vec![CardId::HeadOfTheFamily, CardId::Woodcutter],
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
                CardId::HeadOfTheFamily,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        game.state.players[0].inventory =
            goods(&[(Good::Wood, 5), (Good::Reed, 2), (Good::Food, 3)]);
        if id == "family_growth_then_minor" {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(crate::farm::FarmPlan::Build {
                    rooms: vec![crate::farm::CellId::try_from(2).unwrap()],
                    stables: vec![],
                })
                .unwrap()
                .0;
        }
        if !game.state.spaces.iter().any(|s| s.id == id) {
            game.state.spaces.push(round_space(id));
        }
        game.state.players[1].workers[0] = Some(id.into());
        game.state.players[1].workers.push(Some(id.into()));
        game.state.players[1].newborns.insert(2);
        let place = Command::Place {
            player: 0,
            worker: 0,
            space: id.into(),
        };
        assert!(game.legal_actions().contains(&place), "Head can enter {id}");
        game.apply("head-enter", place).unwrap();
        if matches!(
            id,
            "family_growth_then_minor" | "family_growth_without_room"
        ) {
            crate::e_crop_tests::drive(&mut game, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
            assert_eq!(game.state.players[0].workers.len(), 3);
            assert!(game.state.players[0].newborns.contains(&2));
            assert_eq!(game.space_occupants(id).len(), 4);
            continue;
        }
        crate::e_crop_tests::drive(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        let choices = game.legal_actions();
        match id {
            "p5_build_room_or_traveling_players" => {
                let travel = Command::ChooseTravelingPlayers { player: 0 };
                assert!(choices.contains(&travel));
                game.apply("head-travel", travel).unwrap();
                crate::e_crop_tests::drive(&mut game, |g| {
                    g.state.pending.is_none() && g.state.lifecycle.is_empty()
                });
                assert!(game.observe(0).unwrap().trace.iter().any(|t| {
                    t.action_use.as_ref().is_some_and(|fact| {
                        fact.completed_branches
                            .contains(&crate::ActionBranch::TravelingPlayers)
                    })
                }));
            }
            "p5_occupation_or_family_growth" => {
                let choice = choices
                    .into_iter()
                    .find(|c| {
                        matches!(
                            c,
                            Command::ChooseCard {
                                card: CardId::Woodcutter,
                                ..
                            }
                        )
                    })
                    .expect("occupied alternative still permits an occupation");
                let before_food = game.state.players[0].inventory[&Good::Food];
                game.apply("head-occupation", choice).unwrap();
                crate::e_crop_tests::drive(&mut game, |g| {
                    g.state.pending.is_none() && g.state.lifecycle.is_empty()
                });
                assert_eq!(
                    game.state.players[0].inventory[&Good::Food],
                    before_food - 1
                );
            }
            _ => {
                let build = choices.into_iter().find(|c| matches!(c, Command::ChooseFarm { plan: crate::farm::FarmPlan::Build { rooms, stables }, .. } if rooms.len() == 1 && stables.is_empty())).expect("normal paid room branch remains legal");
                game.apply("head-paid-room", build).unwrap();
                complete(&mut game);
                assert_eq!(game.state.players[0].farm.room_count(), 3);
                assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
                assert!(!game.state.players[0].inventory.contains_key(&Good::Reed));
            }
        }
    }
}

#[test]
fn e_shared_action_spaces_head_family_alternative_requires_room_and_empty_travel_stays_illegal() {
    let mut game = fixture(&[CardId::HeadOfTheFamily]);
    let id = "p5_occupation_or_family_growth";
    game.state.players[1].workers[0] = Some(id.into());
    let before = game.clone();
    assert!(
        game.apply(
            "head-no-room-or-occupation",
            Command::Place {
                player: 0,
                worker: 0,
                space: id.into()
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(crate::farm::FarmPlan::Build {
            rooms: vec![crate::farm::CellId::try_from(2).unwrap()],
            stables: vec![],
        })
        .unwrap()
        .0;
    assert!(
        !game.can_grow_family(0, id),
        "five-player family branch begins in round five"
    );
    game.state.round = 5;
    move_to(&mut game, id);
    let growth = Command::ChooseFamilyGrowth { player: 0 };
    assert!(game.legal_actions().contains(&growth));
    game.apply("head-family-alternative", growth).unwrap();
    complete(&mut game);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.space_occupants(id).len(), 3);

    let mut game = fixture(&[CardId::HeadOfTheFamily, CardId::Conjurer]);
    let id = "p5_build_room_or_traveling_players";
    game.state.players[1].workers[0] = Some(id.into());
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == id)
        .unwrap()
        .accumulation
        .clear();
    let before = game.clone();
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|c| matches!(c, Command::Place { space, .. } if space == id))
    );
    assert!(
        game.apply(
            "head-empty-travel",
            Command::Place {
                player: 0,
                worker: 0,
                space: id.into()
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
}

fn forester_fixture() -> Game {
    let mut game = fixture(&[CardId::MasterForester]);
    let activation = game
        .state
        .card_table
        .activation(CardId::MasterForester)
        .unwrap()
        .event_id;
    game.create_card_action_space(0, CardId::MasterForester, activation)
        .unwrap();
    game
}

#[test]
fn e_shared_action_spaces_forester_creates_empty_space_and_refills_two() {
    let mut game = forester_fixture();
    let id = action_spaces::MASTER_FORESTER_SPACE;
    let find = |game: &Game| {
        game.state
            .spaces
            .iter()
            .find(|s| s.id == id)
            .unwrap()
            .clone()
    };
    assert!(
        find(&game).accumulation.is_empty(),
        "activation occurs after this round's refill"
    );
    assert_eq!(find(&game).refill, goods(&[(Good::Wood, 2)]));
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|c| matches!(c, Command::Place { space, .. } if space == id)),
        "an empty accumulation action cannot be used"
    );
    let activation = game
        .state
        .card_table
        .activation(CardId::MasterForester)
        .unwrap()
        .event_id;
    game.create_card_action_space(0, CardId::MasterForester, activation)
        .unwrap();
    assert_eq!(
        game.state.spaces.iter().filter(|s| s.id == id).count(),
        1,
        "creation is idempotent for this activation"
    );
    for count in [2, 4] {
        let operation = game.operation("replenish-phase", None).unwrap();
        game.state.lifecycle.push_back(rounds::LifecycleStep::new(
            Phase::Replenish,
            2,
            &operation,
            None,
            None,
            rounds::LifecycleEffect::Replenish,
        ));
        game.apply(&format!("refill-{count}"), Command::Advance)
            .unwrap();
        assert_eq!(find(&game).accumulation, goods(&[(Good::Wood, count)]));
    }
}

#[test]
fn e_shared_action_spaces_forester_fee_precedes_take_and_cannot_use_berry_reward() {
    let mut game = forester_fixture();
    let id = action_spaces::MASTER_FORESTER_SPACE;
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == id)
        .unwrap()
        .accumulation = goods(&[(Good::Wood, 4)]);
    game.state.current_player = Some(1);
    game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
    let place = Command::Place {
        player: 1,
        worker: 0,
        space: id.into(),
    };
    let before = game.clone();
    assert!(!game.legal_actions().contains(&place));
    assert!(game.apply("unaffordable-forest", place.clone()).is_err());
    assert_eq!(game, before);
    game.state.players[1].inventory = goods(&[(Good::Food, 2)]);
    let owner_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    assert!(game.legal_actions().contains(&place));
    game.apply("paid-forest", place.clone()).unwrap();
    let prepared = game.clone();
    game.apply("paid-forest", place).unwrap();
    assert_eq!(game, prepared);
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Food) == Some(&(owner_food + 2))
    });
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == id)
            .unwrap()
            .accumulation,
        goods(&[(Good::Wood, 4)])
    );
    assert!(!game.state.players[1].inventory.contains_key(&Good::Food));
    let json = serde_json::to_string(&game).unwrap();
    let mut game: Game = serde_json::from_str(&json).unwrap();
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&4));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(owner_food + 2))
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|e| e.boundary.is_none()
                && matches!(
                    e.result,
                    Some(LifecycleResult::PlayerTransfer { recipient: 0, .. })
                ))
            .count(),
        1
    );
}

#[test]
fn e_shared_action_spaces_scholar_creates_forester_before_same_round_replenishment() {
    let mut game = Game::new(7, 0).unwrap();
    // Model an earned stone house and active Scholar; the round transition and
    // Forester play below use the actual command and lifecycle paths.
    game.state.card_table = CardTable::new([
        vec![CardId::Scholar, CardId::MasterForester],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for _ in 0..2 {
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Renovate {
                route: farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
    }
    game.state.players[0].inventory = goods(&[(Good::Food, 10)]);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Scholar,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.round == 2
            && g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Scholar)
            })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "round");
    assert_eq!(timing.boundary, Boundary::Start);
    let starting_player = game.state.round_starting_player;
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Scholar)
        .unwrap()
        .key;
    game.apply(
        "scholar-forester-grant",
        Command::ChooseEffect { player: 0, key },
    )
    .unwrap();
    let play = Command::ChooseCard {
        player: 0,
        card: CardId::MasterForester,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&play));
    game.apply("scholar-forester-play", play).unwrap();
    let id = action_spaces::MASTER_FORESTER_SPACE;
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.spaces.iter().any(|space| space.id == id)
    });
    assert_eq!(game.state.round, 2);
    assert_eq!(game.state.phase, Phase::RoundStart);
    assert!(
        game.state
            .spaces
            .iter()
            .find(|space| space.id == id)
            .unwrap()
            .accumulation
            .is_empty()
    );
    assert!(!game.state.lifecycle_trace.iter().any(|event| {
        event.round == 2 && matches!(event.result, Some(LifecycleResult::Replenishment { .. }))
    }));
    let saved = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    for continuation in [&mut game, &mut restored] {
        crate::e_crop_tests::drive(continuation, |g| {
            g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        assert!(continuation.state.pending.is_none());
        assert_eq!(continuation.state.current_player, Some(starting_player));
        let space = continuation
            .state
            .spaces
            .iter()
            .find(|space| space.id == id)
            .unwrap();
        assert_eq!(space.accumulation, goods(&[(Good::Wood, 2)]));
        let replenishments: Vec<_> = continuation
            .state
            .lifecycle_trace
            .iter()
            .filter_map(|event| {
                if event.round != 2 || event.boundary.is_some() {
                    return None;
                }
                match &event.result {
                    Some(LifecycleResult::Replenishment { added }) => Some(added),
                    _ => None,
                }
            })
            .collect();
        assert_eq!(replenishments.len(), 1);
        assert_eq!(replenishments[0].get(id), Some(&goods(&[(Good::Wood, 2)])));
        assert!(
            continuation
                .state
                .spaces
                .iter()
                .any(|space| space.id == continuation.round_order[1])
        );
        assert!(continuation.legal_actions().iter().any(
            |command| matches!(command, Command::Place { player, .. } if *player == starting_player)
        ));
        assert!(continuation.action_space_fee(0, id).unwrap().is_none());
    }
    assert_eq!(game, restored);
}

#[test]
fn e_shared_action_spaces_stale_permission_fee_and_self_growth_are_atomic() {
    let mut game = fixture(&[CardId::HeadOfTheFamily]);
    let id = "p5_build_room_or_traveling_players";
    game.state.players[1].workers[0] = Some(id.into());
    game.apply(
        "head-prepare",
        Command::Place {
            player: 0,
            worker: 0,
            space: id.into(),
        },
    )
    .unwrap();
    game.apply("head-before", Command::Advance).unwrap();
    let stored_goods::PlacementPermission::SourceAccess(source) = game
        .state
        .pending
        .as_mut()
        .unwrap()
        .placement_permission
        .as_mut()
        .unwrap()
    else {
        panic!("passive source access");
    };
    *source = crate::occupation_sources::RuleSource::Physical {
        source: crate::occupation_sources::PhysicalRuleSource {
            activation_event_id: source.activation_event_id() + 1,
            ..source.physical()
        },
    };
    let before = game.clone();
    assert!(game.apply("stale-permission", Command::Advance).is_err());
    assert_eq!(game, before);
    game.state.pending = None;
    game.state.players[0].workers.push(Some(id.into()));
    game.state.players[0].newborns.insert(2);
    let before = game.clone();
    assert!(
        game.apply(
            "head-self-newborn",
            Command::Place {
                player: 0,
                worker: 1,
                space: id.into()
            }
        )
        .is_err()
    );
    assert_eq!(game, before);

    let mut game = forester_fixture();
    game.state.current_player = Some(1);
    game.state.players[1].inventory = goods(&[(Good::Food, 2)]);
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == action_spaces::MASTER_FORESTER_SPACE)
        .unwrap()
        .accumulation = goods(&[(Good::Wood, 2)]);
    game.apply(
        "forest-prepare",
        Command::Place {
            player: 1,
            worker: 0,
            space: action_spaces::MASTER_FORESTER_SPACE.into(),
        },
    )
    .unwrap();
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::TransferActionSpaceFee { .. }
            )
        })
    });
    game.state.players[1].inventory.clear();
    let before = game.clone();
    assert!(game.apply("stale-fee", Command::Advance).is_err());
    assert_eq!(game, before);
}

#[test]
fn e_shared_action_spaces_return_home_retains_other_occupants_and_newborns() {
    let mut game = fixture(&[CardId::HeadOfTheFamily]);
    let id = "family_growth_without_room";
    game.state.players[0].workers[0] = Some(id.into());
    game.state.players[0].workers.push(Some(id.into()));
    game.state.players[0].newborns.insert(2);
    game.state.players[1].workers[0] = Some(id.into());
    assert_eq!(game.space_occupants(id).len(), 3);
    for (player, worker, remaining) in [(0, 0, 2), (1, 0, 1), (0, 2, 0)] {
        let operation = game.operation("worker-return", None).unwrap();
        game.state.lifecycle.push_back(rounds::LifecycleStep::new(
            Phase::ReturnHome,
            1,
            &operation,
            None,
            Some(player),
            rounds::LifecycleEffect::ReturnWorker {
                player,
                worker: WorkerRef::Family { index: worker },
            },
        ));
        game.apply(&format!("return-{player}-{worker}"), Command::Advance)
            .unwrap();
        assert_eq!(game.space_occupants(id).len(), remaining);
    }
}

#[test]
fn e_shared_action_spaces_forester_preserves_wood_reactions_and_owner_is_free() {
    for owner_use in [false, true] {
        let mut game = fixture(&[
            CardId::MasterForester,
            CardId::Woodcutter,
            CardId::BerryPicker,
        ]);
        let activation = game
            .state
            .card_table
            .activation(CardId::MasterForester)
            .unwrap()
            .event_id;
        game.create_card_action_space(0, CardId::MasterForester, activation)
            .unwrap();
        let actor = if owner_use { 0 } else { 1 };
        if !owner_use {
            game.state.card_table = CardTable::new([
                vec![CardId::MasterForester],
                vec![CardId::Woodcutter, CardId::BerryPicker],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            for (player, card, id) in [
                (0, CardId::MasterForester, activation),
                (1, CardId::Woodcutter, activation + 1),
                (1, CardId::BerryPicker, activation + 2),
            ] {
                let prepared = game
                    .state
                    .card_table
                    .prepare_play(
                        player,
                        card,
                        &goods(&[(Good::Food, 10)]),
                        CostChoice::Resources,
                        Some(0),
                        1,
                    )
                    .unwrap();
                game.state.card_table.commit_play(prepared, id).unwrap();
            }
            game.next_event_id = activation + 3;
            game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
            game.state.current_player = Some(1);
            game.state
                .spaces
                .iter_mut()
                .find(|s| s.id == action_spaces::MASTER_FORESTER_SPACE)
                .unwrap()
                .accumulation = goods(&[(Good::Wood, 2)]);
            assert!(
                game.action_space_fee(1, action_spaces::MASTER_FORESTER_SPACE)
                    .is_err(),
                "later Berry Picker receipt cannot fund the fee"
            );
            let unaffordable = Command::Place {
                player: 1,
                worker: 0,
                space: action_spaces::MASTER_FORESTER_SPACE.into(),
            };
            assert!(!game.legal_actions().contains(&unaffordable));
            let before = game.clone();
            assert!(
                game.apply("unaffordable-filled-forest", unaffordable)
                    .is_err()
            );
            assert_eq!(game, before);
        }
        game.state.current_player = Some(actor);
        game.state.players[actor].inventory = if owner_use {
            Inventory::new()
        } else {
            goods(&[(Good::Food, 2)])
        };
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == action_spaces::MASTER_FORESTER_SPACE)
            .unwrap()
            .accumulation = goods(&[(Good::Wood, 2)]);
        game.apply(
            "forest-with-reactions",
            Command::Place {
                player: actor,
                worker: 0,
                space: action_spaces::MASTER_FORESTER_SPACE.into(),
            },
        )
        .unwrap();
        crate::e_crop_tests::drive(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(
            game.state.players[actor].inventory.get(&Good::Wood),
            Some(&3)
        );
        assert_eq!(
            game.state.players[actor].inventory.get(&Good::Food),
            Some(&1)
        );
        let bodies: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|e| {
                e.boundary.is_none()
                    && matches!(e.result, Some(LifecycleResult::PlayerTransfer { .. }))
            })
            .collect();
        assert_eq!(bodies.len(), usize::from(!owner_use));
    }
}

fn complete(game: &mut Game) {
    crate::e_crop_tests::drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
fn move_to(game: &mut Game, space: &str) {
    let player = game.state.current_player.unwrap();
    let worker = game.state.players[player]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    game.apply(
        &format!("shared-place-{}", game.ledger.len()),
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    )
    .unwrap();
    crate::e_crop_tests::drive(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            || (g.state.pending.is_none() && g.state.lifecycle.is_empty())
    });
}
fn play(game: &mut Game, space: &str, card: CardId) {
    move_to(game, space);
    let choice = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c, Command::ChooseCard { card: id, .. } if *id == card))
        .expect("real dealt occupation has a complete route");
    game.apply(&format!("shared-card-{}", game.ledger.len()), choice)
        .unwrap();
    complete(game);
}
fn turn(game: &mut Game, round: u8, player: usize) {
    crate::e_crop_tests::drive(game, |g| {
        g.state.round == round
            && g.state.phase == Phase::Work
            && g.state.current_player == Some(player)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
}

#[test]
fn e_shared_action_spaces_real_hand_save_retry_undo_and_public_record() {
    let seed = (0..30_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::E], None)
                .unwrap()
                .hands;
            [
                CardId::MasterForester,
                CardId::FieldWarden,
                CardId::HeadOfTheFamily,
            ]
            .iter()
            .all(|card| hands[0].contains(card))
        })
        .expect("a classic deal contains all three occupations");
    let mut game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
    play(&mut game, "occupation", CardId::MasterForester);
    assert!(
        game.state
            .spaces
            .iter()
            .any(|space| space.id == action_spaces::MASTER_FORESTER_SPACE
                && space.accumulation.is_empty())
    );
    turn(&mut game, 1, 1);
    move_to(&mut game, "starting_player");
    complete(&mut game);
    turn(&mut game, 1, 0);
    play(
        &mut game,
        "p5_occupation_or_family_growth",
        CardId::FieldWarden,
    );
    turn(&mut game, 2, 1);
    move_to(&mut game, "plow_field");
    complete(&mut game);
    turn(&mut game, 2, 0);
    let before_warden = game.clone();
    move_to(&mut game, "plow_field");
    assert_eq!(game.space_occupants("plow_field").len(), 2);
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c, Command::ChooseFarm { .. }))
        .unwrap();
    game.apply("real-shared-plow", command.clone()).unwrap();
    let prepared = game.clone();
    game.apply("real-shared-plow", command).unwrap();
    assert_eq!(game, prepared);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    complete(&mut restored);
    restored
        .apply("undo-shared-plow", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(restored.state, before_warden.state);
    assert_eq!(
        restored.space_occupants("plow_field"),
        vec![WorkerPlacement {
            player: 1,
            worker: WorkerRef::Family { index: 0 }
        }]
    );
    complete(&mut game);
    turn(&mut game, 2, 1);
    let before_fee = game.clone();
    let owner_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let wood = game
        .state
        .spaces
        .iter()
        .find(|s| s.id == action_spaces::MASTER_FORESTER_SPACE)
        .unwrap()
        .accumulation[&Good::Wood];
    let placement = Command::Place {
        player: 1,
        worker: game.state.players[1]
            .workers
            .iter()
            .position(Option::is_none)
            .unwrap(),
        space: action_spaces::MASTER_FORESTER_SPACE.into(),
    };
    let mut bot = before_fee.clone();
    assert!(bot.legal_actions().contains(&placement));
    bot.apply_bot("bot-shared-forest", placement.clone())
        .unwrap();
    complete(&mut bot);
    let completed_bot = bot.clone();
    bot.apply_bot("bot-shared-forest", placement.clone())
        .unwrap();
    assert_eq!(bot, completed_bot, "completed retry must not charge twice");
    assert_eq!(
        bot.apply_bot("bot-forest-undo", Command::Undo { player: 1 }),
        Err(RuleError::BotUndoForbidden)
    );
    assert_eq!(bot, completed_bot);
    assert!(
        bot.apply("human-forest-bot-undo", Command::Undo { player: 1 })
            .is_err()
    );
    assert_eq!(bot, completed_bot);
    let restored_bot: Game = serde_json::from_str(&serde_json::to_string(&bot).unwrap()).unwrap();
    restored_bot.validate().unwrap();
    assert_eq!(restored_bot, bot);
    let bot_replay = bot.record().replay().unwrap();
    bot_replay.validate().unwrap();
    assert_eq!(bot_replay.record(), bot.record());
    assert_eq!(bot_replay.game().state, bot.state);
    game.apply("real-shared-forest", placement.clone()).unwrap();
    let prepared = game.clone();
    game.apply("real-shared-forest", placement).unwrap();
    assert_eq!(game, prepared);
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Food) == Some(&(owner_food + 2))
    });
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == action_spaces::MASTER_FORESTER_SPACE)
            .unwrap()
            .accumulation
            .get(&Good::Wood),
        Some(&wood)
    );
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    game = restored;
    complete(&mut game);
    assert_eq!(
        bot.state, game.state,
        "human and Bot charge and collect identically"
    );
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(owner_food + 2))
    );
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Wood),
        Some(&wood)
    );
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    restored
        .apply("undo-forest-fee", Command::Undo { player: 1 })
        .unwrap();
    assert_eq!(restored.state, before_fee.state);
    turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::HeadOfTheFamily);
    turn(&mut game, 3, 1);
    move_to(&mut game, "p5_occupation_or_family_growth");
    let choice = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c, Command::ChooseCard { .. }))
        .expect("other player has a legal first occupation");
    game.apply("other-occupation", choice).unwrap();
    complete(&mut game);
    turn(&mut game, 3, 0);
    move_to(&mut game, "p5_occupation_or_family_growth");
    let choice = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c, Command::ChooseCard { .. }))
        .expect("Head uses the occupied occupation only on a family-growth alternative");
    game.apply("head-real-occupation", choice).unwrap();
    complete(&mut game);
    assert_eq!(
        game.space_occupants("p5_occupation_or_family_growth").len(),
        2
    );
    game.validate().unwrap();
    let json = serde_json::to_string(&game).unwrap();
    let restored: Game = serde_json::from_str(&json).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let replay = game.record().replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    let mut tampered: Game = serde_json::from_str(&json).unwrap();
    let space = tampered
        .state
        .spaces
        .iter_mut()
        .find(|s| s.id == action_spaces::MASTER_FORESTER_SPACE)
        .unwrap();
    let action_spaces::ActionSpaceSource::Card { ref mut source } = space.source else {
        panic!("card source")
    };
    source.activation_event_id += 1;
    assert!(tampered.validate().is_err());
}
