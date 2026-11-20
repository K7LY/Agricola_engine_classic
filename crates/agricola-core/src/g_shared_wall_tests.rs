use super::*;
use farm::{Animal, AnimalPen, AnimalPlacement, CellId, EdgeId, FarmPlan};
fn cell(n: u8) -> CellId {
    CellId::try_from(n).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("wall-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..240 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command=actions.iter().find(|c|matches!(c,Command::FinishTiming{..}|Command::FinishAction{..})).cloned().or_else(||actions.iter().find(|c|matches!(c,Command::Place{space,..} if ["clay_pit","fishing","traveling_players","day_laborer","p5_clay_3","p5_wood_4","p5_build_room_or_traveling_players"].contains(&space.as_str()))).cloned()).or_else(||game.recommend()).expect("Shared Wall progresses");
        apply(game, command);
    }
    panic!("wall boundary absent");
}
fn activate(game: &mut Game, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &goods(&[(Good::Food, 100), (Good::Wood, 100), (Good::Stone, 100)]),
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    let source = game.state.card_table.rule_source(0, CardId::SharedWall);
    game.state.players[0]
        .farm
        .set_shared_wall_source(source)
        .unwrap();
}
fn fixture(active: bool, extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Academic, CardId::SharedWall]
            .into_iter()
            .chain(extra.iter().copied())
            .collect(),
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, CardId::Academic);
    for &card in extra {
        if !matches!(card, CardId::MadonnaStatue | CardId::MiniPasture) {
            activate(&mut game, card);
        }
    }
    if active {
        activate(&mut game, CardId::SharedWall);
    }
    game
}
fn beside_home() -> Vec<EdgeId> {
    let mut edges: Vec<_> = cell(2)
        .edges()
        .into_iter()
        .filter(|edge| !edge.cells().contains(&cell(1)))
        .collect();
    edges.sort();
    edges
}
fn house_hole(complete: bool) -> farm::Farm {
    farm::Farm::new()
        .plan(FarmPlan::Build {
            rooms: if complete {
                vec![cell(5), cell(10), cell(11), cell(12), cell(7), cell(2)]
            } else {
                vec![cell(5), cell(10), cell(11), cell(12), cell(2)]
            },
            stables: vec![],
        })
        .unwrap()
        .0
}
fn choose_card(game: &mut Game, card: CardId, cost: CostChoice) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let command = Command::ChooseCard {
        player: 0,
        card,
        cost,
    };
    drive(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    assert!(game.legal_actions().contains(&command));
    apply(game, command);
}
fn finish_without_passive_fence_reactions(game: &mut Game) {
    drive(game, |g| {
        if let Some(t) = g.timing_observation() {
            assert!(t.choices.iter().all(|choice| {
                ![CardId::AnimalBreeder, CardId::ShepherdsCrook].contains(&choice.source_card)
            }));
        }
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn g_shared_wall_uses_three_real_fences_and_blocks_other_cell_uses() {
    let mut game = fixture(true, &[]);
    let farm = &game.state.players[0].farm;
    let plan = FarmPlan::Fence {
        edges: beside_home(),
    };
    assert!(farm.legal_fence_plans(3).contains(&plan));
    assert!(farm.has_legal_fence_plan(3));
    let (after, cost) = farm.plan(plan).unwrap();
    assert_eq!(cost, goods(&[(Good::Wood, 3)]));
    assert_eq!(after.fences().len(), 3);
    assert_eq!(after.used_fence_pieces(), 3);
    assert_eq!(after.pastures()[0].cells, BTreeSet::from([cell(2)]));
    assert_eq!(after.pastures()[0].capacity, 2);
    assert_eq!(after.score(&Inventory::new()).pastures, 1);
    assert!(!after.legal_room_cells().contains(&cell(2)));
    assert!(!after.legal_field_cells().contains(&cell(2)));
    assert!(
        after
            .plan(FarmPlan::Build {
                rooms: vec![cell(2)],
                stables: vec![]
            })
            .is_err()
    );
    game.state.players[0].farm = after;
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::SharedWall)
        .unwrap();
    assert_eq!(
        game.state.players[0].farm.shared_wall_source(),
        Some(source)
    );
}
#[test]
fn g_shared_wall_home_only_island_is_the_only_disconnected_exception() {
    let game = fixture(true, &[]);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::SharedWall)
        .unwrap();
    let mut farm = house_hole(true);
    farm.set_shared_wall_source(Some(source)).unwrap();
    assert!(farm.fences().is_empty());
    assert_eq!(farm.pastures()[0].cells, BTreeSet::from([cell(6)]));
    let farm = farm
        .plan(FarmPlan::Fence {
            edges: cell(14).edges().to_vec(),
        })
        .unwrap()
        .0;
    assert_eq!(farm.pastures().len(), 2);
    assert_eq!(farm.used_fence_pieces(), 4);
    assert!(
        farm.plan(FarmPlan::Fence {
            edges: cell(4).edges().to_vec()
        })
        .is_err()
    );
    farm.validate().unwrap();
}
#[test]
fn g_shared_wall_activation_and_room_completion_do_not_emit_rul029_fence_reactions() {
    let extra = [CardId::AnimalBreeder, CardId::ShepherdsCrook];
    let mut game = fixture(false, &extra);
    game.state.players[0].farm = house_hole(true);
    game.state.players[0].inventory = goods(&[(Good::Stone, 1), (Good::Food, 10)]);
    choose_card(&mut game, CardId::SharedWall, CostChoice::Resources);
    finish_without_passive_fence_reactions(&mut game);
    assert_eq!(game.state.players[0].farm.pastures().len(), 1);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 10);
    assert!(game.state.players[0].farm.fences().is_empty());
    assert!(!game.state.trace.iter().any(|e| {
        e.operation
            .as_ref()
            .is_some_and(|o| o.target == "fence-build")
    }));
    let mut game = fixture(true, &extra);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::SharedWall)
        .unwrap();
    let mut farm = house_hole(false);
    farm.set_shared_wall_source(Some(source)).unwrap();
    game.state.players[0].farm = farm;
    game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2), (Good::Food, 10)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    drive(&mut game, |g| {
        g.legal_actions().iter().any(|c|matches!(c,Command::ChooseFarm{plan:FarmPlan::Build{rooms,stables},..}if *rooms==vec![cell(7)]&&stables.is_empty()))
    });
    let command=game.legal_actions().into_iter().find(|c|matches!(c,Command::ChooseFarm{plan:FarmPlan::Build{rooms,stables},..}if *rooms==vec![cell(7)]&&stables.is_empty())).unwrap();
    apply(&mut game, command);
    finish_without_passive_fence_reactions(&mut game);
    assert_eq!(game.state.players[0].farm.pastures().len(), 1);
    assert!(game.state.players[0].farm.fences().is_empty());
    assert!(!game.state.trace.iter().any(|e| {
        e.operation
            .as_ref()
            .is_some_and(|o| o.target == "fence-build")
    }));
}
#[test]
fn g_shared_wall_real_fence_build_keeps_ordinary_animal_breeder_choices() {
    let seed = (0..100)
        .find(|&s| Game::new(s, 0).unwrap().round_order[0] == "fences")
        .unwrap();
    let mut game = fixture(true, &[CardId::AnimalBreeder]);
    let board = Game::new(seed, 0).unwrap();
    game.round_order = board.round_order;
    game.state.spaces = board.state.spaces;
    game.state.players[0].inventory = goods(&[(Good::Wood, 3), (Good::Food, 3)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fences".into(),
        },
    );
    let command = Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Fence {
            edges: beside_home(),
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_substitution: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drive(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::AnimalBreeder)
        })
    });
    assert_eq!(
        game.timing_observation().unwrap().operation.target,
        "fence-build"
    );
}
#[test]
fn g_shared_wall_madonna_removal_retains_incomplete_fences_reopens_housing_and_undo() {
    let mut game = fixture(true, &[CardId::Beanfield, CardId::MadonnaStatue]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Fence {
            edges: beside_home(),
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Sheep, 2)]);
    game.state.players[0].housing = vec![AnimalPlacement {
        pen: AnimalPen::Pasture { anchor: cell(2) },
        animal: Animal::Sheep,
        count: 2,
    }];
    let checkpoint = game.state.clone();
    choose_card(
        &mut game,
        CardId::MadonnaStatue,
        CostChoice::ReturnImprovements {
            cards: vec![CardId::Beanfield, CardId::SharedWall],
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(
        game.state
            .card_table
            .rule_source(0, CardId::SharedWall)
            .is_none()
    );
    assert!(game.state.players[0].farm.shared_wall_source().is_none());
    assert!(game.state.players[0].farm.pastures().is_empty());
    assert_eq!(game.state.players[0].farm.fences().len(), 3);
    assert_eq!(game.state.players[0].farm.used_fence_pieces(), 3);
    assert!(
        game.state.players[0]
            .farm
            .legal_room_cells()
            .contains(&cell(2))
    );
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
    game.state.players[0].farm.validate().unwrap();
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(restored == game);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == checkpoint);
}
#[test]
fn g_shared_wall_still_limits_actual_physical_fences_to_fifteen() {
    let game = fixture(true, &[]);
    let farm = &game.state.players[0].farm;
    let edges: BTreeSet<_> = [2, 3, 4, 7, 8, 9]
        .into_iter()
        .flat_map(|n| cell(n).edges())
        .filter(|edge| !edge.cells().contains(&cell(1)))
        .collect();
    assert_eq!(edges.len(), 16);
    assert!(
        farm.plan(FarmPlan::Fence {
            edges: edges.iter().copied().collect()
        })
        .is_err()
    );
    let shared = cell(3)
        .edges()
        .into_iter()
        .find(|edge| edge.cells().contains(&cell(8)))
        .unwrap();
    let edges = edges.into_iter().filter(|edge| *edge != shared).collect();
    let after = farm.plan(FarmPlan::Fence { edges }).unwrap().0;
    assert_eq!(after.used_fence_pieces(), 15);
    assert_eq!(after.fences().len(), 15);
    after.validate().unwrap();
}
#[test]
fn g_shared_wall_normal_eg_hand_actual_fence_save_retry_undo_public_replay() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..20000)
        .find(|&s| {
            let hand = &setup::deal_cards_from_pool(s, &decks, None).unwrap().hands[0];
            hand.contains(&CardId::Academic)
                && hand.contains(&CardId::SharedWall)
                && Game::with_decks(s, 0, decks.clone()).unwrap().round_order[0] == "fences"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let occupation = Command::ChooseCard {
        player: 0,
        card: CardId::Academic,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    assert!(game.legal_actions().contains(&occupation));
    apply(&mut game, occupation);
    drive(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_reed_stone_wood".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.round == 2
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_reed_stone_wood".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    let card = Command::ChooseCard {
        player: 0,
        card: CardId::SharedWall,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    assert!(game.legal_actions().contains(&card));
    apply(&mut game, card);
    drive(&mut game, |g| {
        g.state.round == 3
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].farm.shared_wall_source(),
        game.state.card_table.rule_source(0, CardId::SharedWall)
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Stone)
            .copied()
            .unwrap_or(0),
        1
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_reed_stone_wood".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    let checkpoint = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "fences".into(),
        },
    );
    let command = Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Fence {
            edges: beside_home(),
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_substitution: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    assert!(game.legal_actions().contains(&command));
    let public = game.record_decision(&command).unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<record::RecordDecision>(&serde_json::to_string(&public).unwrap())
            .unwrap()
            .resolve(&game)
            .unwrap(),
        command
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let result = game.apply("normal-wall-fence", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-wall-fence", command.clone()).unwrap(),
        result
    );
    assert_eq!(saved.apply("normal-wall-fence", command).unwrap(), result);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game == saved);
    assert_eq!(game.state.players[0].farm.fences().len(), 3);
    assert_eq!(game.state.players[0].farm.pastures().len(), 1);
    game.validate().unwrap();
    assert!(game.record().replay().unwrap().game().state == game.state);
    apply(&mut saved, Command::Undo { player: 0 });
    assert!(saved.state == checkpoint);
}

#[test]
fn g_shared_wall_preserves_wagon_fort_and_rejects_mismatched_snapshot_source() {
    let mut game = fixture(true, &[]);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::SharedWall)
        .unwrap();
    let mut farm = house_hole(true).place_wagon_fort(&[cell(6)]).unwrap();
    farm.set_shared_wall_source(Some(source)).unwrap();
    assert!(farm.pastures().is_empty());
    farm.validate().unwrap();
    game.state.players[0]
        .farm
        .set_shared_wall_source(None)
        .unwrap();
    assert_eq!(
        game.validate().unwrap_err(),
        RuleError::InvalidSnapshot("farm boundary source differs from its active card".into())
    );
}
#[test]
fn g_shared_wall_real_home_edges_are_listed_and_fully_fenced_island_survives_return() {
    let game = fixture(true, &[]);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::SharedWall)
        .unwrap();
    let mut full = cell(2).edges().to_vec();
    full.sort();
    assert!(
        game.state.players[0]
            .farm
            .legal_fence_plans(4)
            .contains(&FarmPlan::Fence { edges: full })
    );
    let mut farm = house_hole(true);
    farm.set_shared_wall_source(Some(source)).unwrap();
    farm = farm
        .plan(FarmPlan::Fence {
            edges: cell(14).edges().to_vec(),
        })
        .unwrap()
        .0;
    let mut edges = cell(6).edges().to_vec();
    edges.sort();
    assert!(farm.legal_fence_plans(4).contains(&FarmPlan::Fence {
        edges: edges.clone()
    }));
    farm = farm.plan(FarmPlan::Fence { edges }).unwrap().0;
    farm.set_shared_wall_source(None).unwrap();
    assert_eq!(farm.pastures().len(), 2);
    assert_eq!(farm.used_fence_pieces(), 8);
    farm.validate().unwrap();
    let restored: farm::Farm =
        serde_json::from_value(serde_json::to_value(&farm).unwrap()).unwrap();
    assert_eq!(restored, farm);
}
#[test]
fn g_shared_wall_actual_madonna_return_keeps_completed_island_origin() {
    let mut game = fixture(true, &[CardId::Beanfield, CardId::MadonnaStatue]);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::SharedWall)
        .unwrap();
    let mut farm = house_hole(true);
    farm.set_shared_wall_source(Some(source)).unwrap();
    farm = farm
        .plan(FarmPlan::Fence {
            edges: cell(14).edges().to_vec(),
        })
        .unwrap()
        .0;
    farm = farm
        .plan(FarmPlan::Fence {
            edges: cell(6).edges().to_vec(),
        })
        .unwrap()
        .0;
    game.state.players[0].farm = farm;
    choose_card(
        &mut game,
        CardId::MadonnaStatue,
        CostChoice::ReturnImprovements {
            cards: vec![CardId::Beanfield, CardId::SharedWall],
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].farm.shared_wall_source().is_none());
    assert_eq!(game.state.players[0].farm.pastures().len(), 2);
    assert_eq!(game.state.players[0].farm.fences().len(), 8);
    let origins = game.state.players[0]
        .farm
        .detached_pasture_sources()
        .collect::<Vec<_>>();
    assert_eq!(origins, vec![source.physical()]);
    assert!(
        game.state
            .card_table
            .successful_plays()
            .any(|played| played.card == origins[0].card
                && played.owner == origins[0].owner
                && played.event_id == origins[0].activation_event_id)
    );
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(restored == game);
}

#[test]
fn g_shared_wall_family_stable_does_not_double_pasture_housing() {
    let mut game = fixture(true, &[]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(2)],
        })
        .unwrap()
        .0
        .convert_stable_to_family_room(cell(2))
        .unwrap()
        .plan(FarmPlan::Fence {
            edges: beside_home(),
        })
        .unwrap()
        .0;
    assert_eq!(game.state.players[0].farm.pastures()[0].capacity, 2);
    game.state.players[0].inventory = goods(&[(Good::Sheep, 4)]);
    let receipt = game.operation("goods-receive", None).unwrap();
    game.open_housing(0, receipt, 0, None);
    let placement = |count| AnimalPlacement {
        pen: AnimalPen::Pasture { anchor: cell(2) },
        animal: Animal::Sheep,
        count,
    };
    let excessive = Command::ChooseHousing {
        player: 0,
        plan: livestock::HousingPlan {
            placements: vec![placement(4)],
            released: Inventory::new(),
        },
    };
    let before = game.clone();
    assert!(!game.legal_actions().contains(&excessive));
    assert!(
        game.apply("overfull-shared-wall-pasture", excessive)
            .is_err()
    );
    assert_eq!(game, before);
    let valid = Command::ChooseHousing {
        player: 0,
        plan: livestock::HousingPlan {
            placements: vec![
                placement(2),
                AnimalPlacement {
                    pen: AnimalPen::House {},
                    animal: Animal::Sheep,
                    count: 1,
                },
            ],
            released: goods(&[(Good::Sheep, 1)]),
        },
    };
    let house = AnimalPlacement {
        pen: AnimalPen::House {},
        animal: Animal::Sheep,
        count: 1,
    };
    assert!(game.legal_actions().iter().any(|command| matches!(command,
        Command::ChooseHousing { player: 0, plan }
            if plan.placements.len() == 2
                && plan.placements.contains(&house)
                && plan.placements.contains(&placement(2))
                && plan.released == goods(&[(Good::Sheep, 1)])
    )));
    apply(&mut game, valid);
    drive(&mut game, |game| game.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&3));
    assert!(game.state.players[0].housing.contains(&placement(2)));
}

#[test]
fn g_shared_wall_mini_pasture_cannot_add_an_unrelated_house_edge_for_free() {
    let mut game = fixture(true, &[CardId::MiniPasture]);
    let existing = cell(6);
    let added = cell(5);
    let existing_home_edge = existing
        .edges()
        .into_iter()
        .find(|edge| edge.cells().contains(&cell(1)))
        .unwrap();
    let existing_edges: Vec<_> = existing
        .edges()
        .into_iter()
        .filter(|edge| *edge != existing_home_edge)
        .collect();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Fence {
            edges: existing_edges,
        })
        .unwrap()
        .0;
    assert_eq!(game.state.players[0].farm.pastures().len(), 1);
    let required: Vec<_> = added
        .edges()
        .into_iter()
        .filter(|edge| {
            !edge.cells().contains(&cell(0)) && !game.state.players[0].farm.fences().contains(edge)
        })
        .collect();
    assert_eq!(required.len(), 2);
    let command = |edges| Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Fence { edges },
        room_costs: vec![],
        renovation_cost: None,
        wood_substitution: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    choose_card(&mut game, CardId::MiniPasture, CostChoice::Resources);
    let valid = command(required.clone());
    drive(&mut game, |game| game.legal_actions().contains(&valid));
    let mut extra = required;
    extra.push(existing_home_edge);
    let invalid = command(extra);
    assert!(!game.legal_actions().contains(&invalid));
    let before = game.clone();
    assert!(game.apply("mini-extra-house-edge", invalid).is_err());
    assert_eq!(game, before);
    apply(&mut game, valid);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.fences().len(), 5);
    assert!(
        !game.state.players[0]
            .farm
            .fences()
            .contains(&existing_home_edge)
    );
    assert_eq!(game.state.players[0].farm.pastures().len(), 2);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
}
