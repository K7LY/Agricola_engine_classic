use super::*;
use farm::{CellId, FarmPlan, HouseMaterial};
use farm_actions::FarmCostContext;
fn cell(id: u8) -> CellId {
    CellId::try_from(id).unwrap()
}
#[test]
fn g_gimlet_printed_contract_and_matching_room_costs() {
    let id = CardId::try_from(108077).unwrap();
    let definition = cards::card(id).expect("Gimlet executes");
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1), (Good::Clay, 1)])
        }
    );
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 1);
    for (material, good) in [
        (HouseMaterial::Wood, Good::Wood),
        (HouseMaterial::Clay, Good::Clay),
        (HouseMaterial::Stone, Good::Stone),
    ] {
        assert_eq!(
            cards::quote_room_cost(material, cards::RoomCostChoice::Ordinary, &[id]).unwrap(),
            goods(&[(good, 4), (Good::Reed, 2)])
        );
    }
}
fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("g-construction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..160 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let next = actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["forest", "p5_reed_stone_wood", "reed_bank", "fishing", "traveling_players", "day_laborer", "p5_wood_4", "p5_clay_3"].contains(&space.as_str()))).cloned())
            .or_else(|| game.recommend()).expect("construction continues");
        apply(game, next);
    }
    panic!("construction boundary did not appear");
}
fn fixture(extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut owned = vec![CardId::Gimlet];
    owned.extend_from_slice(extra);
    game.state.card_table =
        CardTable::new([owned.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for card in owned {
        let play = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Wood, 100), (Good::Clay, 100), (Good::Food, 100)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(play, event).unwrap();
    }
    game.state.players[0].inventory = goods(&[(Good::Wood, 20), (Good::Reed, 10)]);
    game
}
fn quote(game: &Game, plan: &FarmPlan, grant: Option<&cards::GrantedAction>) -> Inventory {
    let room_costs = match plan {
        FarmPlan::Build { rooms, .. } => vec![cards::RoomCostChoice::Ordinary; rooms.len()],
        _ => vec![],
    };
    game.quote_farm_cost(
        0,
        &game.state.players[0].farm,
        plan,
        &room_costs,
        None,
        FarmCostContext {
            wood_substitution: None,
            grant,
            work_turn: None,
            decline_hedge_keeper: false,
        },
    )
    .unwrap()
}
#[test]
fn g_gimlet_stable_budget_uses_completed_builds_and_combines_free_sources() {
    let mut game = fixture(&[]);
    let first = FarmPlan::Build {
        rooms: vec![],
        stables: vec![cell(6)],
    };
    let two = FarmPlan::Build {
        rooms: vec![],
        stables: vec![cell(7), cell(8)],
    };
    assert_eq!(quote(&game, &two, None), goods(&[(Good::Wood, 2)]));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            player: 0,
            plan: first,
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&19));
    assert_eq!(quote(&game, &two, None), goods(&[(Good::Wood, 3)]));
    assert_eq!(quote(&game, &two, None), goods(&[(Good::Wood, 3)]));
    let actual: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::FarmBody)
        .filter_map(|entry| entry.farm.as_ref()?.stable_discount)
        .collect();
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].stables, 1);
    assert_eq!(
        actual[0].source,
        game.state
            .card_table
            .rule_source(0, CardId::Gimlet)
            .unwrap()
    );
    game.state.round = 2;
    assert_eq!(quote(&game, &two, None), goods(&[(Good::Wood, 2)]));
    let free = fixture(&[CardId::Sawhorse]);
    let three = FarmPlan::Build {
        rooms: vec![],
        stables: vec![cell(6), cell(7), cell(8)],
    };
    assert_eq!(quote(&free, &three, None), goods(&[(Good::Wood, 2)]));
    assert!(
        quote(
            &free,
            &FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell(6)]
            },
            None
        )
        .is_empty()
    );
    let cheap = cards::GrantedAction::BuildStable {
        cost: goods(&[(Good::Wood, 1)]),
    };
    assert!(
        quote(
            &fixture(&[]),
            &FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell(6)]
            },
            Some(&cheap)
        )
        .is_empty()
    );
}
#[test]
fn g_gimlet_normal_hand_paid_discount_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..3000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Gimlet)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    let ready = |game: &Game| {
        game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    };
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    drive(&mut game, ready);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "clay_pit".into(),
        },
    );
    drive(&mut game, |game| game.state.round == 2 && ready(game));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Gimlet,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Gimlet,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, ready);
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "build_rooms_or_stables".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let command = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(6), cell(7)],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    assert!(game.legal_actions().contains(&command));
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("gimlet-build", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("gimlet-build", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(saved.apply("gimlet-build", command).unwrap(), accepted);
    assert_eq!(game, saved);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    drive(&mut saved, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.stables().len(), 2);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
#[test]
fn g_stone_crane_printed_cost_and_opponent_operation_contract() {
    let id = CardId::try_from(108112).unwrap();
    let definition = cards::card(id).expect("Stone Crane executes");
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 2), (Good::Stone, 2)])
        }
    );
    assert_eq!(
        definition.prerequisite,
        cards::Prerequisite::Occupations { minimum: 2 }
    );
    assert_eq!(definition.printed_points, 1);
    assert_eq!(definition.abilities.len(), 2);
    assert!(
        definition
            .abilities
            .iter()
            .all(|ability| ability.selector == cards::Selector::OtherPlayer
                && ability.trigger.boundary == Boundary::After
                && ability.execution == abilities::Execution::Optional)
    );
}
fn crane_fixture() -> Game {
    crane_fixture_with(&[])
}
fn crane_fixture_with(extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 1).unwrap();
    let mut owned = vec![CardId::Academic, CardId::StoneCrane, CardId::Gimlet];
    owned.extend_from_slice(extra);
    game.state.card_table =
        CardTable::new([owned.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for card in owned {
        let play = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[
                    (Good::Food, 100),
                    (Good::Wood, 100),
                    (Good::Clay, 100),
                    (Good::Stone, 100),
                ]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(play, event).unwrap();
    }
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 7),
        (Good::Clay, 2),
        (Good::Stone, 2),
        (Good::Reed, 3),
    ]);
    game.state.players[1].inventory = goods(&[(Good::Wood, 12), (Good::Reed, 4)]);
    game
}
fn discounted(good: Good) -> cards::RoomCostChoice {
    cards::RoomCostChoice::Modified {
        base_card: None,
        substitutions: cards::HouseCostPlan {
            miser: false,
            cat_lover: None,
            spars: None,
            designer: None,
            reed: cards::ReedCostPlan::Ordinary,
            frame: None,
            construction_discount: Some(good),
            contractor_resource: None,
            expert_builder: Default::default(),
        },
    }
}
fn opponent_extends_one_room(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    drive(game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 1 && pending.stage == Stage::ActionChoice)
    });
    apply(
        game,
        Command::ChooseFarm {
            wood_substitution: None,
            player: 1,
            plan: FarmPlan::Build {
                rooms: vec![cell(2)],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            renovation_cost: None,
            wood_carver: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
}

fn choose_crane(game: &mut Game) {
    drive(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "house-extend"
                && timing.boundary == Boundary::After
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::StoneCrane)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::StoneCrane)
        .unwrap()
        .key;
    apply(game, Command::ChooseEffect { player: 0, key });
    drive(game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 0 && pending.stage == Stage::ActionChoice)
    });
}

#[test]
fn g_stone_crane_extension_combines_all_required_wood_carver_discounts() {
    let mut game = crane_fixture_with(&[CardId::WoodCarver]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Reed, 2)]);
    opponent_extends_one_room(&mut game);
    choose_crane(&mut game);
    let command = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![cell(2)],
            stables: vec![],
        },
        room_costs: vec![discounted(Good::Wood)],
        renovation_cost: None,
        wood_carver: Some(wood_carver::FarmDiscount::Room { cell: cell(2) }),
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[1].farm.room_count(), 3);
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn g_stone_crane_reaction_allows_dock_worker_conversion_before_extension() {
    let mut game = crane_fixture_with(&[CardId::DockWorker]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 7)]);
    opponent_extends_one_room(&mut game);
    let conversion = Command::ConvertCard {
        player: 0,
        card: CardId::DockWorker,
        recipe_index: 1,
        units: 1,
    };
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "house-extend" && timing.boundary == Boundary::After
        }) && game.legal_actions().contains(&conversion)
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 7)]));
    apply(&mut game, conversion);
    choose_crane(&mut game);
    let command = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![cell(2)],
            stables: vec![],
        },
        room_costs: vec![discounted(Good::Reed)],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert!(game.state.players[0].inventory.is_empty());
}
#[test]
fn g_stone_crane_actual_extension_bounds_rooms_and_combines_costs() {
    let mut game = crane_fixture();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            player: 1,
            plan: FarmPlan::Build {
                rooms: vec![cell(2), cell(3)],
                stables: vec![cell(9)],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary; 2],
            renovation_cost: None,
            wood_carver: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "house-extend"
                && timing.boundary == Boundary::After
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::StoneCrane)
        })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::StoneCrane)
        .unwrap();
    assert!(matches!(
        choice.effect,
        rule_actions::TimingEffect::GrantAction {
            action: cards::GrantedAction::CopyExtension {
                maximum_rooms: 2,
                material: HouseMaterial::Wood
            }
        }
    ));
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 0 && pending.stage == Stage::ActionChoice)
    });
    let copy = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![cell(2), cell(3)],
            stables: vec![],
        },
        room_costs: vec![discounted(Good::Wood), discounted(Good::Reed)],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    assert!(game.legal_actions().contains(&copy));
    let wrong = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![cell(2), cell(3), cell(4)],
            stables: vec![],
        },
        room_costs: vec![discounted(Good::Wood); 3],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    let before = game.clone();
    assert!(game.apply("too-many-crane-rooms", wrong).is_err());
    assert_eq!(game, before);
    apply(&mut game, copy);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert!(game.state.players[0].farm.stables().is_empty());
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), None);
    let costs: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| {
            event.actor == 0
                && event.stage == Stage::PaymentBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.target == "goods-pay")
        })
        .filter_map(|event| event.farm.as_ref().map(|fact| fact.cost.clone()))
        .collect();
    assert_eq!(
        costs,
        vec![
            goods(&[(Good::Wood, 3), (Good::Reed, 2)]),
            goods(&[(Good::Wood, 4), (Good::Reed, 1)])
        ]
    );
    let ordinary = FarmPlan::Build {
        rooms: vec![cell(7)],
        stables: vec![],
    };
    assert!(
        game.quote_farm_cost(
            0,
            &game.state.players[0].farm,
            &ordinary,
            &[discounted(Good::Wood)],
            None,
            FarmCostContext {
                wood_substitution: None,
                grant: None,
                work_turn: None,
                decline_hedge_keeper: false,
            }
        )
        .is_err()
    );
}
#[test]
fn g_stone_crane_renovation_grant_copies_only_next_material_and_whole_cost() {
    let game = crane_fixture();
    let grant = cards::GrantedAction::CopyRenovation {
        from: HouseMaterial::Wood,
    };
    let plan = FarmPlan::Renovate {
        route: farm::RenovationRoute::NextMaterial,
    };
    let choices = game.granted_farm_choices(0, &grant);
    assert!(choices.iter().all(|choice| matches!(
        choice.plan,
        FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial
        }
    )));
    let selected = cards::HouseCostPlan {
        miser: false,
        cat_lover: None,
        spars: None,
        designer: None,
        reed: cards::ReedCostPlan::Ordinary,
        frame: None,
        construction_discount: Some(Good::Clay),
        contractor_resource: None,
        expert_builder: Default::default(),
    };
    assert_eq!(
        game.quote_farm_cost(
            0,
            &game.state.players[0].farm,
            &plan,
            &[],
            Some(selected),
            FarmCostContext {
                wood_substitution: None,
                grant: Some(&grant),
                work_turn: None,
                decline_hedge_keeper: false,
            }
        )
        .unwrap(),
        goods(&[(Good::Clay, 1), (Good::Reed, 1)])
    );
    assert!(
        game.quote_farm_cost(
            0,
            &game.state.players[0].farm,
            &plan,
            &[],
            Some(selected),
            FarmCostContext {
                wood_substitution: None,
                grant: None,
                work_turn: None,
                decline_hedge_keeper: false,
            }
        )
        .is_err()
    );
}
fn normal_ready(game: &Game, player: usize) -> bool {
    game.state.current_player == Some(player)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
fn normal_drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let next = actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["clay_pit", "p5_clay_3", "fishing", "traveling_players", "day_laborer", "grain_seeds", "plow_field", "p5_animals"].contains(&space.as_str()))).cloned())
            .or_else(|| game.recommend()).expect("normal construction continues");
        apply(game, next);
    }
    panic!("normal construction boundary did not appear");
}
fn normal_place(game: &mut Game, player: usize, worker: usize, space: &str) {
    assert!(normal_ready(game, player));
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
}
fn normal_card(game: &mut Game, card: CardId) {
    normal_drive(game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseCard { card: candidate, .. } if *candidate == card))
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
}
#[test]
fn g_stone_crane_normal_hand_context_payment_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..20000)
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0];
            hand.contains(&CardId::StoneCrane) && hand.contains(&CardId::Academic)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    normal_place(&mut game, 0, 0, "occupation");
    normal_card(&mut game, CardId::Academic);
    normal_drive(&mut game, |game| normal_ready(game, 1));
    normal_place(&mut game, 1, 0, "forest");
    normal_drive(&mut game, |game| normal_ready(game, 0));
    normal_place(&mut game, 0, 1, "p5_reed_stone_wood");
    normal_drive(&mut game, |game| normal_ready(game, 1));
    normal_place(&mut game, 1, 1, "reed_bank");
    normal_drive(&mut game, |game| {
        game.state.round == 2 && normal_ready(game, 0)
    });
    normal_place(&mut game, 0, 0, "p5_reed_stone_wood");
    normal_drive(&mut game, |game| normal_ready(game, 1));
    normal_place(&mut game, 1, 0, "forest");
    normal_drive(&mut game, |game| normal_ready(game, 0));
    normal_place(&mut game, 0, 1, "starting_player");
    normal_card(&mut game, CardId::StoneCrane);
    normal_drive(&mut game, |game| normal_ready(game, 1));
    normal_place(&mut game, 1, 1, "reed_bank");
    normal_drive(&mut game, |game| {
        game.state.round == 3 && normal_ready(game, 0)
    });
    normal_place(&mut game, 0, 0, "p5_wood_4");
    normal_drive(&mut game, |game| normal_ready(game, 1));
    normal_place(&mut game, 1, 0, "build_rooms_or_stables");
    normal_drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            player: 1,
            plan: FarmPlan::Build {
                rooms: vec![cell(2)],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            renovation_cost: None,
            wood_carver: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
    normal_drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "house-extend"
                && timing.boundary == Boundary::After
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::StoneCrane)
        })
    });
    let before = game.state.clone();
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::StoneCrane)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    normal_drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 0 && pending.stage == Stage::ActionChoice)
    });
    let command = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![cell(2)],
            stables: vec![],
        },
        room_costs: vec![discounted(Good::Wood)],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    assert!(game.legal_actions().contains(&command));
    let wood_before = game.state.players[0].inventory[&Good::Wood];
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("crane-copied-room", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("crane-copied-room", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(saved.apply("crane-copied-room", command).unwrap(), accepted);
    assert_eq!(game, saved);
    normal_drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    normal_drive(&mut saved, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        wood_before - 4
    );
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
