use super::*;
use farm::{CellId, FarmPlan};
use z_animal_fences::FarmCardAction;

fn cell(id: u8) -> CellId {
    CellId::try_from(id).unwrap()
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.timing_observation().is_none()
}

#[test]
fn cz_marker_cards_match_the_printed_cost_and_field_requirement() {
    let wagon = cards::card(CardId::try_from(107016).unwrap()).expect("Wagon Fort executes");
    let hops = cards::card(CardId::try_from(107018).unwrap()).expect("Hops Field executes");
    assert_eq!(
        wagon.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(hops.printed_points, 0);
}

#[test]
fn cz_wagon_marker_spends_a_real_piece_and_blocks_all_building() {
    let mut wire = serde_json::to_value(Farm::new()).unwrap();
    wire["purpose_markers"] = serde_json::json!({"2":{"kind":"wagon_fort"}});
    let farm: Farm = serde_json::from_value(wire).expect("typed Wagon marker is valid farm state");
    assert_eq!(farm.used_fence_pieces(), 1);
    assert!(!farm.unused_cells().contains(&cell(2)));
    assert!(!farm.legal_stable_cells().contains(&cell(2)));
    assert!(!farm.legal_room_cells().contains(&cell(2)));
    for key in ["02", "-1", "15", "x"] {
        let mut bad = serde_json::to_value(Farm::new()).unwrap();
        bad["purpose_markers"] = serde_json::json!({key: {"kind":"wagon_fort"}});
        assert!(serde_json::from_value::<Farm>(bad).is_err());
    }
    assert!(
        farm.plan(FarmPlan::Fence {
            edges: cell(2).edges().to_vec()
        })
        .is_err()
    );
    assert!(
        farm.plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(2)]
        })
        .is_err()
    );
}

#[test]
fn cz_hops_marker_keeps_field_scoring_but_cannot_be_sown_or_overbook_fences() {
    let original = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0;
    let mut wire = serde_json::to_value(&original).unwrap();
    wire["purpose_markers"] = serde_json::json!({"2":{"kind":"hops_field","fences":4}});
    let hops: Farm =
        serde_json::from_value(wire.clone()).expect("typed Hops marker is valid farm state");
    assert_eq!(hops.fields(), original.fields());
    assert_eq!(
        hops.score(&Inventory::new()).fields,
        original.score(&Inventory::new()).fields
    );
    assert!(hops.empty_fields().is_empty());
    assert_eq!(hops.used_fence_pieces(), 4);
    assert!(
        hops.plan(FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell(2).into(),
                crop: farm::Crop::Grain,
            }]
        })
        .is_err()
    );
    let mut exhausted = wire.clone();
    for index in 3..=13 {
        exhausted["purpose_markers"][index.to_string()] = serde_json::json!({"kind":"wagon_fort"});
    }
    let full: Farm = serde_json::from_value(exhausted.clone()).unwrap();
    assert_eq!(full.used_fence_pieces(), 15);
    exhausted["purpose_markers"]["14"] = serde_json::json!({"kind":"wagon_fort"});
    assert!(serde_json::from_value::<Farm>(exhausted).is_err());
    for amount in [0, 5] {
        wire["purpose_markers"]["2"]["fences"] = amount.into();
        assert!(serde_json::from_value::<Farm>(wire.clone()).is_err());
    }
    wire["purpose_markers"] = serde_json::json!({"3":{"kind":"hops_field","fences":1}});
    assert!(serde_json::from_value::<Farm>(wire).is_err());
}

#[test]
fn cz_hops_rejects_a_card_field_as_its_physical_prerequisite() {
    let context = cards::PlayPlanContext {
        owned_cards: &[],
        occupations: 0,
        other_player_occupations: &[],
        farm: cards::FarmFacts {
            empty_crop_fields: 1,
            ..Default::default()
        },
        occupation_food_cost: None,
        round: 1,
    };
    assert!(matches!(
        cards::plan_play(CardId::HopsField, &context, cards::CostChoice::Resources),
        Err(cards::CardError::PrerequisiteNotMet)
    ));
}

#[test]
fn cz_hops_preserves_field_identity_and_adjacency_but_blocks_card_sowing() {
    let field = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0;
    let hops = field.place_hops_field(cell(2), 1).unwrap();
    assert_eq!(hops.cell(cell(2)), field.cell(cell(2)));
    assert_eq!(hops.legal_field_cells(), field.legal_field_cells());
    let extended = hops
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(3)],
        })
        .expect("a Hops Field still connects an adjacent physical field")
        .0;
    assert_eq!(extended.fields(), vec![cell(2), cell(3)]);
    assert_eq!(extended.empty_fields(), vec![cell(3)]);
    assert!(hops.return_wagon_fort(&[cell(2)]).is_err());

    let mut game = Game::new(7, 0).unwrap();
    game.state.players[0].farm = hops;
    game.state.players[0].inventory = goods(&[(Good::Grain, 1), (Good::Vegetable, 1)]);
    for grant in [
        cards::GrantedAction::Sow {
            maximum_plantings: Some(1),
            crop: Some(farm::Crop::Vegetable),
        },
        cards::GrantedAction::SowReducedGrain,
    ] {
        assert!(
            game.granted_farm_choices(0, &grant).is_empty(),
            "card sowing must not offer the Hops Field: {grant:?}"
        );
    }
    for crop in [farm::Crop::Grain, farm::Crop::Vegetable] {
        let plan = FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell(2).into(),
                crop,
            }],
        };
        assert!(
            game.plan_farm_with_crops(0, &game.state.players[0].farm, &plan, None)
                .is_err(),
            "an explicitly submitted sowing plan must reject the Hops Field"
        );
    }
}

#[test]
fn cz_purpose_markers_share_pieces_with_pastures_maypole_and_card_reservations() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::FenceDeliveryman, CardId::FencePlacer],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate_fixture(&mut game, CardId::FenceDeliveryman);
    activate_fixture(&mut game, CardId::FencePlacer);
    game.state
        .card_table
        .place_fence_marker(0, CardId::FencePlacer, "day_laborer".into())
        .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 20)]);
    let farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Fence {
            edges: cell(14).edges().to_vec(),
        })
        .unwrap()
        .0
        .place_maypole(cell(3))
        .unwrap();
    for farm in [farm.clone(), farm.tip_maypole().unwrap()] {
        game.state.players[0].farm = farm;
        assert_eq!(game.state.players[0].farm.used_fence_pieces(), 5);
        assert_eq!(game.available_fence_pieces(0, None), 1);
        assert!(
            game.preview_card_farm_movement(
                0,
                &FarmCardMovement::PlaceWagonFort {
                    cells: vec![cell(4), cell(5)],
                },
            )
            .is_err()
        );
        assert!(
            game.preview_card_farm_movement(
                0,
                &FarmCardMovement::PlaceHopsField {
                    cell: cell(2),
                    fences: 2,
                },
            )
            .is_err()
        );
        game.state.players[0].farm = game
            .preview_card_farm_movement(
                0,
                &FarmCardMovement::PlaceHopsField {
                    cell: cell(2),
                    fences: 1,
                },
            )
            .unwrap();
        assert_eq!(game.available_fence_pieces(0, None), 0);
        for action in [
            FarmCardAction::PlaceWagonFort,
            FarmCardAction::PlaceHopsField,
            FarmCardAction::PlaceMaypole,
        ] {
            assert!(game.farm_card_movements(0, action).is_empty());
        }
        assert!(
            game.state.players[0]
                .farm
                .return_wagon_fort(&[cell(2)])
                .is_err()
        );
    }
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("cz-markers-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..180 {
        if condition(game) {
            return;
        }
        apply(game, game.recommend().expect("bounded continuation"));
    }
    panic!("short marker operation did not settle");
}
fn play_fixture(card: CardId) -> Game {
    let owned = if card == CardId::FiveYearPlan {
        &[CardId::Fieldsman, CardId::Woodcutter, CardId::Beanfield][..]
    } else {
        &[]
    };
    play_fixture_with_owned(card, owned)
}

fn activate_fixture(game: &mut Game, card: CardId) {
    let farm = game.card_farm_facts(0);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &goods(&[(Good::Wood, 100), (Good::Food, 100), (Good::Stone, 100)]),
            cards::CostChoice::Resources,
            card_table::CardPlayConditions {
                occupation_food_cost: Some(0),
                farm,
                owner_on_fishing: false,
            },
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(prepared, activation, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}

fn play_fixture_with_owned(card: CardId, owned: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        std::iter::once(card).chain(owned.iter().copied()).collect(),
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 4), (Good::Grain, 1)]);
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0;
    if card == CardId::FiveYearPlan {
        game.state.players[0].inventory = goods(&[(Good::Grain, 2), (Good::Vegetable, 1)]);
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell(2), cell(3)],
            })
            .unwrap()
            .0;
    }
    if matches!(card, CardId::WineCellar | CardId::StorageShed) {
        game.state.players[0].inventory = goods(&[(Good::Stone, 2), (Good::Sheep, 2)]);
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell(14)],
            })
            .unwrap()
            .0;
        game.state.players[0].housing = vec![
            farm::AnimalPlacement {
                pen: farm::AnimalPen::House {},
                animal: farm::Animal::Sheep,
                count: 1,
            },
            farm::AnimalPlacement {
                pen: farm::AnimalPen::UnfencedStable { cell: cell(14) },
                animal: farm::Animal::Sheep,
                count: 1,
            },
        ];
    }
    for &owned_card in owned {
        activate_fixture(&mut game, owned_card);
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == card))
    });
    game
}
fn choose_marker(game: &mut Game, card: CardId, movement: FarmCardMovement) {
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == card)
        .unwrap()
        .key;
    apply(
        game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::FarmCardMovement { movement },
        },
    );
}

#[test]
fn cz_hops_real_payment_precedes_marker_and_food_receipt_without_construction() {
    let mut game = play_fixture(CardId::HopsField);
    let trace_start = game.state.lifecycle_trace.len();
    choose_marker(
        &mut game,
        CardId::HopsField,
        FarmCardMovement::PlaceHopsField {
            cell: cell(2),
            fences: 4,
        },
    );
    until(&mut game, settled);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Grain, 1), (Good::Food, 4)])
    );
    assert_eq!(game.state.players[0].farm.hops_fence_count(), 4);
    assert_eq!(game.calculate_outcome().scores[0].cards, 4);
    assert!(
        game.legal_sow_plans(0, &game.state.players[0].inventory, None)
            .is_empty()
    );
    let targets: Vec<_> = game.state.lifecycle_trace[trace_start..]
        .iter()
        .filter(|entry| entry.boundary.is_none())
        .map(|entry| entry.operation.target.as_str())
        .collect();
    let payment = targets
        .iter()
        .position(|&target| target == "goods-pay")
        .unwrap();
    let marker = targets
        .iter()
        .position(|&target| target == "hops-field-place")
        .unwrap();
    let receive = targets
        .iter()
        .position(|&target| target == "goods-receive")
        .unwrap();
    assert!(payment < marker && marker < receive);
    assert!(!targets.contains(&"fence-build"));
}

#[test]
fn cz_explicit_marker_choice_rejects_unaffordable_payment_without_consuming_the_window() {
    for card in [CardId::HopsField, CardId::WagonFort] {
        let mut game = play_fixture(card);
        game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Grain, 1)]);
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap()
            .key;
        let (unaffordable, affordable) = if card == CardId::HopsField {
            (
                FarmCardMovement::PlaceHopsField {
                    cell: cell(2),
                    fences: 4,
                },
                FarmCardMovement::PlaceHopsField {
                    cell: cell(2),
                    fences: 1,
                },
            )
        } else {
            (
                FarmCardMovement::PlaceWagonFort {
                    cells: vec![cell(3), cell(4)],
                },
                FarmCardMovement::PlaceWagonFort {
                    cells: vec![cell(3)],
                },
            )
        };
        let command = |movement| Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::FarmCardMovement { movement },
        };
        let before = game.clone();
        let record_before = game.record();
        assert!(
            game.apply("explicit-marker-affordability", command(unaffordable))
                .is_err(),
            "an explicit unaffordable marker payment was accepted: {card:?}"
        );
        assert!(game.state == before.state, "rejected choice changed state");
        assert!(
            game.ledger == before.ledger,
            "rejected choice changed the ledger"
        );
        assert!(
            game.record() == record_before,
            "rejected choice changed the public record"
        );
        assert!(
            game == before,
            "rejected choice changed internal game state"
        );
        game.apply("explicit-marker-affordability", command(affordable))
            .expect("the same window and unused command ID accept an affordable choice");
        until(&mut game, settled);
        assert_eq!(game.state.players[0].farm.used_fence_pieces(), 1);
        let expected = if card == CardId::HopsField {
            goods(&[(Good::Grain, 1), (Good::Food, 1)])
        } else {
            goods(&[(Good::Grain, 1)])
        };
        assert_eq!(game.state.players[0].inventory, expected);
    }
}

#[test]
fn cz_marker_payments_ignore_construction_discounts_and_fencing_reactions() {
    let construction_cards = [
        CardId::Sawhorse,
        CardId::WoodCarver,
        CardId::HedgeKeeper,
        CardId::Farmer,
        CardId::Stableman,
    ];
    for card in [CardId::WagonFort, CardId::HopsField] {
        let mut game = play_fixture_with_owned(card, &construction_cards);
        let trace_start = game.state.lifecycle_trace.len();
        let movement = if card == CardId::WagonFort {
            FarmCardMovement::PlaceWagonFort {
                cells: vec![cell(3), cell(4), cell(8), cell(9)],
            }
        } else {
            FarmCardMovement::PlaceHopsField {
                cell: cell(2),
                fences: 4,
            }
        };
        choose_marker(&mut game, card, movement);
        until(&mut game, settled);
        assert_eq!(game.state.players[0].farm.used_fence_pieces(), 4);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0),
            0,
            "purpose markers pay one wood per piece despite construction discounts"
        );
        assert!(game.state.players[0].farm.fences().is_empty());
        assert!(game.state.players[0].farm.stables().is_empty());
        for animal in [Good::Sheep, Good::Boar, Good::Cattle] {
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&animal)
                    .copied()
                    .unwrap_or(0),
                0
            );
        }
        for source_card in construction_cards {
            let activation = game
                .state
                .card_table
                .activation(source_card)
                .unwrap()
                .event_id;
            assert_eq!(
                game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                    activation_event_id: activation
                }),
                0,
                "purpose markers must not consume a construction card: {source_card:?}"
            );
        }
        let bodies: Vec<_> = game.state.lifecycle_trace[trace_start..]
            .iter()
            .filter(|entry| entry.boundary.is_none())
            .map(|entry| entry.operation.target.as_str())
            .collect();
        assert_eq!(
            bodies
                .iter()
                .filter(|&&target| target == "goods-pay")
                .count(),
            1
        );
        assert_eq!(
            bodies
                .iter()
                .filter(|&&target| target == "wagon-fort-place" || target == "hops-field-place")
                .count(),
            1
        );
        assert!(!bodies.contains(&"fence-build"));
    }
}

#[test]
fn cz_wagon_returns_only_its_own_pieces_without_refunding_wood() {
    let mut game = play_fixture(CardId::WagonFort);
    choose_marker(
        &mut game,
        CardId::WagonFort,
        FarmCardMovement::PlaceWagonFort {
            cells: vec![cell(3), cell(4)],
        },
    );
    until(&mut game, settled);
    assert_eq!(game.available_fence_pieces(0, None), 13);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    game.state.current_player = Some(0);
    let activation = game
        .state
        .card_table
        .activation(CardId::WagonFort)
        .unwrap()
        .event_id;
    let key = abilities::BoundaryKey::Ability {
        instance_id: activation,
        ability_index: 1,
    };
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::FarmCardMovement {
            movement: FarmCardMovement::ReturnWagonFort {
                cells: vec![cell(3)],
            },
        },
    };
    let receipt = game.apply("wagon-return", command.clone()).unwrap();
    assert_eq!(game.apply("wagon-return", command).unwrap(), receipt);
    until(&mut game, settled);
    assert_eq!(game.available_fence_pieces(0, None), 14);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    assert!(game.state.players[0].farm.unused_cells().contains(&cell(3)));
    assert!(!game.state.players[0].farm.unused_cells().contains(&cell(4)));
    let before = game.clone();
    assert!(
        game.state.players[0]
            .farm
            .return_wagon_fort(&[cell(2)])
            .is_err()
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.available_fence_pieces(0, None), 13);
    assert_eq!(
        game.state.players[0].inventory,
        before.state.players[0].inventory
    );
}

#[test]
fn cz_marker_body_rejects_an_expired_physical_card_source() {
    let mut game = play_fixture(CardId::HopsField);
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::HopsField)
        .unwrap()
        .key;
    let source = AbilityReceiptSource {
        key,
        source: game
            .state
            .card_table
            .rule_source(0, CardId::HopsField)
            .unwrap(),
        trigger_event_id: game.timing_observation().unwrap().operation.event_id,
    };
    game.state.card_table = CardTable::new([vec![], vec![], vec![], vec![], vec![]]).unwrap();
    let before = game.clone();
    assert!(
        game.move_card_farm(
            0,
            &source,
            &FarmCardMovement::PlaceHopsField {
                cell: cell(2),
                fences: 1
            }
        )
        .is_err()
    );
    assert!(game == before, "rejected movement changed the game");
}

#[test]
fn cz_madonna_return_keeps_completed_farm_changes_but_ends_owned_card_benefits() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::WagonFort, CardId::HopsField, CardId::MadonnaStatue],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Grain, 1)]);
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0;
    activate_fixture(&mut game, CardId::WagonFort);
    activate_fixture(&mut game, CardId::HopsField);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .place_wagon_fort(&[cell(3)])
        .unwrap()
        .place_hops_field(cell(2), 4)
        .unwrap();
    let farm_before = game.state.players[0].farm.clone();
    let fields_before = farm_before.score(&Inventory::new()).fields;
    assert_eq!(game.calculate_outcome().scores[0].cards, 4);
    let return_wagon = Command::ChooseEffectOption {
        player: 0,
        key: abilities::BoundaryKey::Ability {
            instance_id: game
                .state
                .card_table
                .activation(CardId::WagonFort)
                .unwrap()
                .event_id,
            ability_index: 1,
        },
        option: rule_actions::EffectOption::FarmCardMovement {
            movement: FarmCardMovement::ReturnWagonFort {
                cells: vec![cell(3)],
            },
        },
    };
    assert!(game.during_ability_choices().contains(&return_wagon));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    short_until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::MadonnaStatue,
            cost: cards::CostChoice::ReturnImprovements {
                cards: vec![CardId::WagonFort, CardId::HopsField],
            },
        },
    );
    short_until(&mut game, settled);
    assert!(
        game.state.players[0].farm == farm_before,
        "returning the cards changed their completed physical farm alterations"
    );
    let farm = &game.state.players[0].farm;
    assert_eq!(farm.purpose_markers().len(), 2);
    assert_eq!(farm.used_fence_pieces(), 5);
    assert_eq!(game.available_fence_pieces(0, None), 10);
    assert!(!farm.unused_cells().contains(&cell(3)));
    assert_eq!(farm.score(&Inventory::new()).fields, fields_before);
    assert!(
        game.legal_sow_plans(0, &game.state.players[0].inventory, None)
            .is_empty()
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
    assert_eq!(
        game.calculate_outcome().scores[0].cards,
        i64::from(cards::card(CardId::MadonnaStatue).unwrap().printed_points),
        "the returned Hops Field no longer supplies its four bonus points"
    );
    for card in [CardId::WagonFort, CardId::HopsField] {
        assert!(!game.state.card_table.owned(0).unwrap().contains(&card));
        assert!(game.state.card_table.activation(card).is_none());
    }
    game.state.current_player = Some(0);
    assert!(!game.during_ability_choices().contains(&return_wagon));
    let before_rejection = game.clone();
    assert!(
        game.apply("returned-wagon-cannot-withdraw", return_wagon)
            .is_err()
    );
    assert!(
        game == before_rejection,
        "expired withdrawal changed the game"
    );
}

fn short_step(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map(|c| Command::ChooseEffect {
                player: timing.player,
                key: c.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    let legal = game.legal_actions();
    legal.iter().find(|c| matches!(c, Command::FinishAction { .. }))
        .or_else(|| legal.iter().find(|c| matches!(c, Command::Place { space, .. }
            if ["grain_seeds", "day_laborer", "clay_pit", "reed_bank", "vegetable_seeds"].contains(&space.as_str()))))
        .cloned().unwrap_or_else(|| game.recommend().unwrap())
}
fn short_until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..180 {
        if condition(game) {
            return;
        }
        apply(game, short_step(game));
    }
    panic!("normal short card operation did not settle");
}
#[test]
fn cz_wagon_normal_e_cz_hand_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::Cz];
    let seed = (0..100)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&CardId::WagonFort)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    short_until(&mut game, settled);
    short_until(&mut game, |g| {
        g.state.current_player == Some(0) && settled(g)
    });
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    short_until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::WagonFort,
            cost: cards::CostChoice::Resources,
        },
    );
    short_until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::WagonFort))
    });
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::WagonFort)
        .unwrap()
        .key;
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::FarmCardMovement {
            movement: FarmCardMovement::PlaceWagonFort {
                cells: vec![cell(2), cell(3)],
            },
        },
    };
    let transition = game.apply("normal-wagon-pieces", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-wagon-pieces", command.clone()).unwrap(),
        transition
    );
    assert_eq!(
        saved.apply("normal-wagon-pieces", command).unwrap(),
        transition
    );
    short_until(&mut game, settled);
    short_until(&mut saved, settled);
    assert!(game == saved, "resumed marker choice diverged");
    assert_eq!(game.state.players[0].farm.used_fence_pieces(), 2);
    let settled: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(settled == game, "settled marker snapshot changed");
    settled.validate().unwrap();
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "public record replay diverged"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Undo did not restore the action start"
    );
}

#[test]
fn cz_wine_cellar_printed_definition_requires_a_real_unfenced_stable() {
    let card = cards::card(CardId::try_from(107019).unwrap()).expect("Wine Cellar executes");
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Stone, 2)])
        }
    );
    assert_eq!(card.printed_points, 1);
    assert_eq!(
        card.prerequisite,
        cards::Prerequisite::UnfencedStables { minimum: 1 }
    );
}

#[test]
fn delta_storage_shed_counts_a_removed_stable_toward_the_piece_limit() {
    let mut game = play_fixture(CardId::StorageShed);
    let pick = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: rule_actions::EffectOption::FarmCardMovement {
                        movement: FarmCardMovement::MoveStableToShed { .. }
                    },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, pick);
    until(&mut game, |game| game.housing_observation().is_some());
    let farm = &game.state.players[0].farm;
    assert!(farm.stables().is_empty());
    assert!(farm.unused_cells().contains(&cell(14)));
    assert_eq!(game.card_farm_facts(0).built_stables, 1);
    let (full, _) = farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(11), cell(12), cell(14)],
        })
        .unwrap();
    assert_eq!(full.used_stable_pieces(), 4);
    assert!(full.legal_stable_cells().is_empty());
}

#[test]
fn cz_wine_cellar_holds_its_physical_piece_without_stable_capacity_or_score() {
    let built = Farm::new()
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(14)],
        })
        .unwrap()
        .0;
    let mut wire = serde_json::to_value(&built).unwrap();
    wire["purpose_markers"] = serde_json::json!({"14":{"kind":"wine_cellar"}});
    let cellar: Farm =
        serde_json::from_value(wire).expect("a converted unfenced stable is a valid marker");
    assert!(cellar.stables().is_empty());
    assert_eq!(cellar.used_stable_pieces(), 1);
    assert_eq!(cellar.room_count(), 2);
    assert_eq!(cellar.family_room_count(), 2);
    assert_eq!(cellar.unused_cells(), built.unused_cells());
    assert_eq!(
        cellar.score(&Inventory::new()),
        built.score(&Inventory::new())
    );
    assert!(!cellar.unused_cells().contains(&cell(14)));
    assert!(
        !cellar
            .animal_capacities()
            .iter()
            .any(|c| matches!(c.pen, farm::AnimalPen::UnfencedStable { cell: c } if c == cell(14)))
    );
    let fenced = cellar
        .plan(FarmPlan::Fence {
            edges: cell(14).edges().to_vec(),
        })
        .unwrap()
        .0;
    assert_eq!(fenced.pastures()[0].capacity, 2);
    assert_eq!(fenced.pastures()[0].stables, 0);
    assert!(fenced.stables().is_empty());
    assert_eq!(fenced.used_stable_pieces(), 1);
    assert_eq!(fenced.wine_cellar(), Some(cell(14)));
    assert!(
        fenced
            .animal_capacities()
            .iter()
            .any(|pen| matches!(pen.pen, farm::AnimalPen::Pasture { .. })
                && pen.capacities == [2, 2, 2])
    );
    assert_eq!(fenced.score(&Inventory::new()).fenced_stables, 0);
    assert!(cellar.convert_stable_to_family_room(cell(14)).is_err());
    let full = cellar
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(11), cell(12), cell(13)],
        })
        .unwrap()
        .0;
    assert_eq!(full.used_stable_pieces(), 4);
    assert_eq!(
        full.stables(),
        BTreeSet::from([cell(11), cell(12), cell(13)])
    );
    assert!(full.legal_stable_cells().is_empty());
    let mut game = Game::new(7, 0).unwrap();
    game.state.players[0].farm = full;
    assert_eq!(game.card_farm_facts(0).built_stables, 3);
    assert_eq!(game.card_farm_facts(0).unfenced_stables, 3);
    let full = &game.state.players[0].farm;
    assert!(
        full.plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(10)]
        })
        .is_err()
    );
}

#[test]
fn cz_wine_cellar_actual_play_rehouses_animals_and_preserves_partial_retry_undo() {
    let mut game = play_fixture(CardId::WineCellar);
    let initial = game.clone();
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::WineCellar)
        .unwrap()
        .key;
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::FarmCardMovement {
            movement: FarmCardMovement::ConvertStableToWineCellar { cell: cell(14) },
        },
    };
    let result = game.apply("cellar-convert", command.clone()).unwrap();
    assert_eq!(game.apply("cellar-convert", command).unwrap(), result);
    until(&mut game, |g| g.housing_observation().is_some());
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let housing = game.housing_observation().unwrap();
    assert_eq!(housing.recommended.released, goods(&[(Good::Sheep, 1)]));
    let command = Command::ChooseHousing {
        player: 0,
        plan: housing.recommended,
    };
    apply(&mut game, command.clone());
    apply(&mut saved, command);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game == saved, "resumed Wine Cellar housing diverged");
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Sheep, 1)]));
    assert_eq!(game.card_farm_facts(0).built_stables, 0);
    assert_eq!(game.card_farm_facts(0).unfenced_stables, 0);
    assert_eq!(game.state.players[0].farm.used_stable_pieces(), 1);
    assert_eq!(game.state.players[0].farm.wine_cellar(), Some(cell(14)));
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|e| e.operation.target == "stable-build")
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state.players[0].farm.wine_cellar().is_none());
    assert_eq!(
        game.state.players[0].farm.used_stable_pieces(),
        initial.state.players[0].farm.used_stable_pieces()
    );
}

#[test]
fn cz_wine_cellar_regular_field_phase_receives_owner_food_once() {
    let mut game = play_fixture(CardId::WineCellar);
    choose_marker(
        &mut game,
        CardId::WineCellar,
        FarmCardMovement::ConvertStableToWineCellar { cell: cell(14) },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    let other_food: Vec<_> = game.state.players[1..]
        .iter()
        .map(|player| player.inventory.get(&Good::Food).copied().unwrap_or(0))
        .collect();
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.operation.target == "harvest-field" && t.boundary == Boundary::During
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    assert_eq!(
        timing
            .choices
            .iter()
            .filter(|c| c.source_card == CardId::WineCellar)
            .count(),
        1
    );
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::WineCellar)
        .unwrap()
        .key;
    let command = Command::ChooseEffect { player: 0, key };
    let result = game.apply("cellar-income", command.clone()).unwrap();
    assert_eq!(game.apply("cellar-income", command).unwrap(), result);
    until(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Food) == Some(&2)
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(
        game.state.players[1..]
            .iter()
            .map(|player| player.inventory.get(&Good::Food).copied().unwrap_or(0))
            .collect::<Vec<_>>(),
        other_food
    );
}

#[test]
fn cz_wine_cellar_and_emergency_housing_keep_distinct_stable_semantics() {
    let stable = Farm::new()
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(14)],
        })
        .unwrap()
        .0;
    let family_room = stable.convert_stable_to_family_room(cell(14)).unwrap();
    assert_eq!(family_room.stables(), stable.stables());
    assert_eq!(family_room.used_stable_pieces(), 1);
    assert_eq!(family_room.family_room_count(), 3);
    assert!(family_room.convert_stable_to_wine_cellar(cell(14)).is_err());
    let cellar = stable.convert_stable_to_wine_cellar(cell(14)).unwrap();
    assert!(cellar.convert_stable_to_family_room(cell(14)).is_err());
    let mut game = Game::new(7, 0).unwrap();
    game.state.players[0].farm = family_room.clone();
    assert_eq!(game.card_farm_facts(0).built_stables, 1);
    assert_eq!(game.card_farm_facts(0).unfenced_stables, 0);
    for (farm, expected_stables, expected_points) in [(family_room, 1, 1), (cellar, 0, 0)] {
        let fenced = farm
            .plan(FarmPlan::Fence {
                edges: cell(14).edges().to_vec(),
            })
            .unwrap()
            .0;
        assert_eq!(fenced.pastures()[0].capacity, 2);
        assert_eq!(fenced.pastures()[0].stables, expected_stables);
        assert_eq!(
            fenced.score(&Inventory::new()).fenced_stables,
            expected_points
        );
    }
}

#[test]
fn cz_wine_cellar_conflicting_family_room_marker_is_rejected_without_panicking() {
    let stable = Farm::new()
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(14)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Fence {
            edges: cell(14).edges().to_vec(),
        })
        .unwrap()
        .0;
    let mut wire = serde_json::to_value(stable).unwrap();
    wire["stable_family_room"] = serde_json::json!(14);
    wire["purpose_markers"] = serde_json::json!({
        "3": {"kind": "wagon_fort"},
        "14": {"kind": "wine_cellar"}
    });
    let result = std::panic::catch_unwind(|| serde_json::from_value::<Farm>(wire));
    assert!(
        matches!(result, Ok(Err(_))),
        "conflicting purpose markers must return a parse error"
    );
}

#[test]
fn cz_wine_cellar_body_rechecks_live_source_activation_and_conversion_cell() {
    let mut game = play_fixture(CardId::WineCellar);
    choose_marker(
        &mut game,
        CardId::WineCellar,
        FarmCardMovement::ConvertStableToWineCellar { cell: cell(14) },
    );
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::FarmCardMovement { .. }
            )
        })
    });
    let rounds::LifecycleEffect::FarmCardMovement { source, .. } =
        &game.state.lifecycle.front().unwrap().effect
    else {
        unreachable!()
    };
    assert!(game.ability_payment_active(0, source));
    let mut control = game.clone();
    apply(&mut control, Command::Advance);
    assert_eq!(control.state.players[0].farm.wine_cellar(), Some(cell(14)));
    for fault in 0..6 {
        let mut stale = game.clone();
        match fault {
            0 => stale.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap(),
            1 => {
                stale.state.card_table =
                    CardTable::new([vec![CardId::WineCellar], vec![], vec![], vec![], vec![]])
                        .unwrap();
                activate_fixture(&mut stale, CardId::WineCellar);
            }
            2 => {
                stale.state.players[0].farm = stale.state.players[0]
                    .farm
                    .plan(FarmPlan::Fence {
                        edges: cell(14).edges().to_vec(),
                    })
                    .unwrap()
                    .0
            }
            3 => {
                stale.state.players[0].farm = stale.state.players[0]
                    .farm
                    .convert_stable_to_family_room(cell(14))
                    .unwrap()
            }
            _ => {
                let rounds::LifecycleEffect::FarmCardMovement { source, .. } =
                    &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                if fault == 4 {
                    source.source = crate::occupation_sources::RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            card: CardId::HopsField,
                            ..source.source.physical()
                        },
                    };
                } else {
                    source.source = crate::occupation_sources::RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            activation_event_id: source.activation_event_id() + 1,
                            ..source.source.physical()
                        },
                    };
                }
            }
        }
        let before = stale.clone();
        assert!(
            stale.apply("stale-cellar-body", Command::Advance).is_err(),
            "accepted stale cellar fault {fault}"
        );
        assert!(
            stale == before,
            "rejected cellar fault {fault} changed the game"
        );
    }
}

#[test]
fn cz_wine_cellar_receives_no_income_from_manure_or_harvest_end() {
    let mut game = play_fixture_with_owned(CardId::WineCellar, &[CardId::Manure]);
    choose_marker(
        &mut game,
        CardId::WineCellar,
        FarmCardMovement::ConvertStableToWineCellar { cell: cell(14) },
    );
    until(&mut game, settled);
    game.state.players[0].inventory.insert(Good::Food, 7);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell(2).into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    game.state.phase = Phase::RoundEnd;
    game.state.current_player = None;
    let round = game.operation("round", None).unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::RoundEnd,
        1,
        &round,
        Some(Boundary::End),
        None,
        rounds::LifecycleEffect::None,
    ));
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Manure)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Manure)
        .unwrap()
        .key;
    let trace_start = game.state.lifecycle_trace.len();
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| !game.has_in_flight_extra_field_harvest(0));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&7));
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    assert_eq!(
        game.state.players[0].farm.crops(),
        goods(&[(Good::Grain, 2)])
    );
    assert!(
        game.state.lifecycle_trace[trace_start..]
            .iter()
            .any(|event| {
                event.operation.target == "harvest-field" && event.boundary == Some(Boundary::End)
            })
    );
    assert!(!game.state.lifecycle_trace[trace_start..].iter().any(|event| matches!(
        &event.result,
        Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::WineCellar
    )));
    until(&mut game, settled);
    game.state.phase = Phase::Harvest;
    game.state.round = 4;
    game.state.current_player = None;
    let harvest = game.operation("harvest", None).unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::Harvest,
        4,
        &harvest,
        Some(Boundary::End),
        None,
        rounds::LifecycleEffect::None,
    ));
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&7));
}

#[test]
fn cz_wine_cellar_madonna_return_keeps_piece_like_maypole_but_ends_income() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::WineCellar, CardId::Maypole, CardId::MadonnaStatue],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(14)],
        })
        .unwrap()
        .0;
    activate_fixture(&mut game, CardId::WineCellar);
    activate_fixture(&mut game, CardId::Maypole);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .convert_stable_to_wine_cellar(cell(14))
        .unwrap()
        .place_maypole(cell(2))
        .unwrap();
    let farm_before = game.state.players[0].farm.clone();
    assert_eq!(game.calculate_outcome().scores[0].cards, 3);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    short_until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::MadonnaStatue,
            cost: cards::CostChoice::ReturnImprovements {
                cards: vec![CardId::WineCellar, CardId::Maypole],
            },
        },
    );
    short_until(&mut game, settled);
    assert!(
        game.state.players[0].farm == farm_before,
        "returned cards changed completed farm alterations"
    );
    assert_eq!(game.state.players[0].farm.used_stable_pieces(), 1);
    assert_eq!(game.state.players[0].farm.used_fence_pieces(), 1);
    assert!(game.state.players[0].farm.stables().is_empty());
    assert_eq!(
        game.calculate_outcome().scores[0].cards,
        i64::from(cards::card(CardId::MadonnaStatue).unwrap().printed_points)
    );
    for card in [CardId::WineCellar, CardId::Maypole] {
        assert!(!game.state.card_table.owned(0).unwrap().contains(&card));
        assert!(game.state.card_table.activation(card).is_none());
    }
    let inventory_before = game.state.players[0].inventory.clone();
    let trace_start = game.state.lifecycle_trace.len();
    game.state.phase = Phase::Harvest;
    game.state.round = 4;
    game.state.current_player = None;
    let harvest = game.operation("harvest", None).unwrap();
    let field = game
        .operation("harvest-field", Some(harvest.event_id))
        .unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::Harvest,
        4,
        &field,
        Some(Boundary::During),
        None,
        rounds::LifecycleEffect::None,
    ));
    short_until(&mut game, settled);
    assert_eq!(
        game.state.players[0].inventory, inventory_before,
        "a returned Wine Cellar must not add field-phase income"
    );
    assert!(
        !game.state.lifecycle_trace[trace_start..]
            .iter()
            .any(|event| matches!(
                &event.result,
                Some(LifecycleResult::AbilityReceipt { source, .. })
                    if source.card() == CardId::WineCellar
            )),
        "the field phase emitted income from the returned Wine Cellar"
    );
    assert!(
        game.state.players[0].farm == farm_before,
        "later field phase changed returned-card markers"
    );
}

#[test]
fn cz_five_year_plan_requires_two_occupations_and_an_empty_physical_field() {
    let card = CardId::try_from(107024).unwrap();
    let definition = cards::card(card).expect("Five Year Plan executes");
    assert_eq!(definition.kind, cards::CardKind::MinorImprovement);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(cards::metadata(card).min_players, None);
    for (occupations, physical, allowed) in [(1, 1, false), (2, 0, false), (2, 1, true)] {
        let context = cards::PlayPlanContext {
            owned_cards: &[],
            occupations,
            other_player_occupations: &[],
            farm: cards::FarmFacts {
                empty_physical_fields: physical,
                empty_crop_fields: 2,
                ..Default::default()
            },
            occupation_food_cost: None,
            round: 1,
        };
        assert_eq!(
            cards::plan_play(card, &context, cards::CostChoice::Resources).is_ok(),
            allowed
        );
    }
}

#[test]
fn cz_claimed_field_is_used_land_without_a_scoring_field_or_a_crop_site() {
    let original = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3)],
        })
        .unwrap()
        .0;
    let mut wire = serde_json::to_value(&original).unwrap();
    wire["purpose_markers"] = serde_json::json!({"2":{"kind":"claimed_field"}});
    let farm: Farm = serde_json::from_value(wire).expect("typed claim marker");
    assert_eq!(farm.fields(), original.fields());
    assert_eq!(farm.score(&Inventory::new()).fields, -1);
    assert_eq!(
        farm.score(&Inventory::new()).unused_cells,
        original.score(&Inventory::new()).unused_cells
    );
    assert_eq!(farm.used_fence_pieces(), 0);
    assert_eq!(farm.empty_fields(), vec![cell(3)]);
    assert!(
        farm.plan(FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell(2).into(),
                crop: farm::Crop::Grain
            }]
        })
        .is_err()
    );
}

#[test]
fn cz_five_year_plan_claim_then_card_and_physical_sow_uses_fieldsman_after() {
    let mut game = play_fixture(CardId::FiveYearPlan);
    assert!(game.timing_observation().unwrap().choices.iter().all(|c| {
        c.key
            != abilities::BoundaryKey::Ability {
                instance_id: game
                    .state
                    .card_table
                    .activation(CardId::FiveYearPlan)
                    .unwrap()
                    .event_id,
                ability_index: 1,
            }
    }));
    choose_marker(
        &mut game,
        CardId::FiveYearPlan,
        FarmCardMovement::ClaimField { cell: cell(2) },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices.iter().any(|c| {
                c.source_card == CardId::FiveYearPlan
                    && matches!(
                        c.key,
                        abilities::BoundaryKey::Ability {
                            ability_index: 1,
                            ..
                        }
                    )
            })
        })
    });
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(game, saved);
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::FiveYearPlan)
        .unwrap()
        .key;
    let choose = Command::ChooseEffect { player: 0, key };
    apply(&mut game, choose.clone());
    apply(&mut saved, choose);
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.space == "farm_grant" && p.stage == Stage::ActionChoice)
    });
    until(&mut saved, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.space == "farm_grant" && p.stage == Stage::ActionChoice)
    });
    let plan = FarmPlan::Sow {
        plantings: vec![
            farm::Planting {
                site: cell(3).into(),
                crop: farm::Crop::Grain,
            },
            farm::Planting {
                site: SowSite::Card {
                    card: CardId::Beanfield,
                    slot: 0,
                },
                crop: farm::Crop::Vegetable,
            },
        ],
    };
    let command = Command::ChooseFarm {
        construction_payment: None,
        player: 0,
        plan,
        room_costs: vec![],
        renovation_cost: None,
        decline_hedge_keeper: false,
        wood_substitution: None,
        wood_carver: None,
    };
    let mut stale = game.clone();
    stale.state.card_table = CardTable::new([vec![], vec![], vec![], vec![], vec![]]).unwrap();
    let before = stale.clone();
    assert!(stale.apply("expired-five-year", command.clone()).is_err());
    assert_eq!(stale, before);
    let id = format!("cz-markers-{}", game.ledger.len());
    let receipt = game.apply(&id, command.clone()).unwrap();
    assert_eq!(game.apply(&id, command.clone()).unwrap(), receipt);
    apply(&mut saved, command);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    assert_eq!(
        game.state.players[0].farm.crops(),
        goods(&[(Good::Grain, 6)])
    );
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Vegetable, 5)])
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
    assert_eq!(game.state.players[0].farm.claimed_field(), Some(cell(2)));
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(game, restored);
    game.state.players[0].farm.validate().unwrap();
    game.state.players[0].card_crops.validate().unwrap();
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|e| e.operation.target == "crop-place")
    );
}

#[test]
fn cz_five_year_plan_claim_can_be_undone_and_sowing_can_be_declined() {
    let mut game = play_fixture(CardId::FiveYearPlan);
    choose_marker(
        &mut game,
        CardId::FiveYearPlan,
        FarmCardMovement::ClaimField { cell: cell(2) },
    );
    until(&mut game, |g| {
        g.state.players[0].farm.claimed_field().is_some() && g.timing_observation().is_some()
    });
    apply(&mut game, Command::FinishTiming { player: 0 });
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].farm.crops().is_empty());
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Grain, 2), (Good::Vegetable, 1)])
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state.players[0].farm.claimed_field(), None);
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::FiveYearPlan)
    );
}

#[test]
fn cz_five_year_plan_normal_e_cz_hand_claim_save_retry_undo_public_record() {
    let (mut game, before) = normal_five_year_hand(false);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

fn normal_five_year_hand(with_madonna: bool) -> (Game, State) {
    let decks = vec![Deck::E, Deck::Cz];
    let simple_occupations = |hand: &Vec<CardId>| {
        hand.iter()
            .copied()
            .filter(|&card| {
                cards::card(card).is_ok_and(|d| {
                    d.kind == cards::CardKind::Occupation
                        && d.abilities
                            .iter()
                            .all(|a| a.trigger.target != cards::Target::CardPlay)
                })
            })
            .collect::<Vec<_>>()
    };
    let seed = (0..if with_madonna { 10_000 } else { 300 })
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0];
            hand.contains(&CardId::FiveYearPlan)
                && simple_occupations(hand).len() >= 2
                && (!with_madonna
                    || (hand.contains(&CardId::MadonnaStatue) && hand.contains(&CardId::Beanfield)))
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    let occupations = simple_occupations(
        &game
            .state
            .card_table
            .hand(0)
            .unwrap()
            .iter()
            .copied()
            .collect(),
    );
    for card in occupations.into_iter().take(2) {
        normal_five_year_until(&mut game, |g| {
            g.state.current_player == Some(0)
                && g.state.pending.is_none()
                && g.state.lifecycle.is_empty()
                && g.legal_actions()
                    .iter()
                    .any(|c| matches!(c,Command::Place {player:0,space,..} if space=="occupation"))
        });
        let place = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c,Command::Place {player:0,space,..} if space == "occupation"))
            .unwrap();
        apply(&mut game, place);
        normal_five_year_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card,
                cost: cards::CostChoice::Resources,
            },
        );
        normal_five_year_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
    }
    normal_five_year_until(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    let place = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c,Command::Place {player:0,space,..} if space=="plow_field"))
        .unwrap();
    apply(&mut game, place);
    normal_five_year_until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let target = game.state.players[0].farm.legal_field_cells()[0];
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            player: 0,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![target],
            },
            room_costs: vec![],
            renovation_cost: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
        },
    );
    normal_five_year_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    normal_five_year_until(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    let before = game.state.clone();
    let place = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c,Command::Place {player:0,space,..} if space=="starting_player"))
        .unwrap();
    apply(&mut game, place);
    normal_five_year_until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::FiveYearPlan,
            cost: cards::CostChoice::Resources,
        },
    );
    normal_five_year_until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::FiveYearPlan)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::FiveYearPlan)
        .unwrap()
        .key;
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::FarmCardMovement {
            movement: FarmCardMovement::ClaimField { cell: target },
        },
    };
    let receipt = game
        .apply("normal-five-year-claim", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("normal-five-year-claim", command).unwrap(),
        receipt
    );
    normal_five_year_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    let saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(saved, game);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    (game, before)
}

fn normal_five_year_until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if condition(game) {
            return;
        }
        assert!(
            game.state.round <= 3,
            "Five Year Plan fixture must stay in the first three rounds"
        );
        apply(game, short_step(game));
    }
    panic!(
        "bounded normal Five Year Plan did not settle: round={} phase={:?}",
        game.state.round, game.state.phase
    );
}

#[test]
fn cz_five_year_plan_scoring_claim_does_not_satisfy_rakes_field_minimum() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![CardId::Rake], vec![], vec![], vec![], vec![]]).unwrap();
    activate_fixture(&mut game, CardId::Rake);
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3), cell(4), cell(7), cell(8)],
        })
        .unwrap()
        .0;
    assert_eq!(game.calculate_outcome().scores[0].cards, 2);
    game.state.players[0].farm = game.state.players[0].farm.claim_field(cell(2)).unwrap();
    assert_eq!(game.calculate_outcome().scores[0].cards, 0);
}

fn five_year_sow_choice(game: &mut Game) {
    choose_marker(
        game,
        CardId::FiveYearPlan,
        FarmCardMovement::ClaimField { cell: cell(2) },
    );
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.choices.iter().any(|choice| {
                choice.source_card == CardId::FiveYearPlan
                    && matches!(
                        choice.key,
                        BoundaryKey::Ability {
                            ability_index: 1,
                            ..
                        }
                    )
            })
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::FiveYearPlan)
        .unwrap()
        .key;
    apply(game, Command::ChooseEffect { player: 0, key });
    until(game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
        })
    });
}

fn five_year_sow_command(plan: FarmPlan) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 0,
        plan,
        room_costs: vec![],
        renovation_cost: None,
        decline_hedge_keeper: false,
        wood_carver: None,
    }
}

#[test]
fn cz_five_year_plan_claim_is_mandatory_and_rejects_stale_choices_atomically() {
    let game = play_fixture(CardId::FiveYearPlan);
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::FiveYearPlan)
        .unwrap()
        .key;
    let claim = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::FarmCardMovement {
            movement: FarmCardMovement::ClaimField { cell: cell(2) },
        },
    };
    for command in [
        Command::FinishTiming { player: 0 },
        Command::ChooseEffect {
            player: 0,
            key: BoundaryKey::Ability {
                instance_id: game
                    .state
                    .card_table
                    .activation(CardId::FiveYearPlan)
                    .unwrap()
                    .event_id,
                ability_index: 1,
            },
        },
    ] {
        let mut rejected = game.clone();
        let before = rejected.clone();
        assert!(rejected.apply("claim-must-precede-sow", command).is_err());
        assert_eq!(rejected, before);
    }
    for fault in 0..3 {
        let mut stale = game.clone();
        match fault {
            0 => stale.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap(),
            1 => {
                stale.state.players[0].farm = stale.state.players[0]
                    .farm
                    .plan(FarmPlan::Sow {
                        plantings: vec![farm::Planting {
                            site: cell(2).into(),
                            crop: farm::Crop::Grain,
                        }],
                    })
                    .unwrap()
                    .0
            }
            _ => {
                stale.state.players[0].farm = stale.state.players[0]
                    .farm
                    .place_hops_field(cell(2), 1)
                    .unwrap()
            }
        }
        let before = stale.clone();
        assert!(stale.apply("stale-five-year-claim", claim.clone()).is_err());
        assert_eq!(
            stale, before,
            "rejected claim changed state for fault {fault}"
        );
    }
}

#[test]
fn cz_five_year_plan_claim_body_rechecks_live_source_and_field() {
    let mut game = play_fixture(CardId::FiveYearPlan);
    choose_marker(
        &mut game,
        CardId::FiveYearPlan,
        FarmCardMovement::ClaimField { cell: cell(2) },
    );
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::FarmCardMovement { .. }
                )
        })
    });
    let mut control = game.clone();
    apply(&mut control, Command::Advance);
    assert_eq!(control.state.players[0].farm.claimed_field(), Some(cell(2)));
    for fault in 0..4 {
        let mut stale = game.clone();
        match fault {
            0 => stale.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap(),
            1 => {
                let rounds::LifecycleEffect::FarmCardMovement { source, .. } =
                    &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                source.source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        activation_event_id: source.activation_event_id() + 1,
                        ..source.source.physical()
                    },
                };
            }
            2 => {
                stale.state.players[0].farm = stale.state.players[0]
                    .farm
                    .plan(FarmPlan::Sow {
                        plantings: vec![farm::Planting {
                            site: cell(2).into(),
                            crop: farm::Crop::Vegetable,
                        }],
                    })
                    .unwrap()
                    .0
            }
            _ => {
                stale.state.players[0].farm = stale.state.players[0]
                    .farm
                    .place_hops_field(cell(2), 1)
                    .unwrap()
            }
        }
        let before = stale.clone();
        assert!(
            stale
                .apply("stale-five-year-body", Command::Advance)
                .is_err()
        );
        assert_eq!(
            stale, before,
            "rejected claim body changed state for fault {fault}"
        );
    }
}

#[test]
fn cz_five_year_plan_grant_excludes_wood_food_and_its_claimed_field() {
    let mut game = play_fixture_with_owned(
        CardId::FiveYearPlan,
        &[
            CardId::Fieldsman,
            CardId::Woodcutter,
            CardId::Beanfield,
            CardId::Copse,
            CardId::Vineyard,
        ],
    );
    five_year_sow_choice(&mut game);
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Food, 2), (Good::Grain, 2)]);
    let invalid = [
        farm::Planting {
            site: cell(2).into(),
            crop: farm::Crop::Grain,
        },
        farm::Planting {
            site: SowSite::Card {
                card: CardId::Copse,
                slot: 0,
            },
            crop: farm::Crop::Wood,
        },
        farm::Planting {
            site: SowSite::Card {
                card: CardId::Vineyard,
                slot: 0,
            },
            crop: farm::Crop::Food,
        },
    ];
    for planting in invalid {
        let mut rejected = game.clone();
        let before = rejected.clone();
        let command = five_year_sow_command(FarmPlan::Sow {
            plantings: vec![
                farm::Planting {
                    site: cell(3).into(),
                    crop: farm::Crop::Grain,
                },
                planting,
            ],
        });
        assert!(rejected.apply("invalid-five-year-sow", command).is_err());
        assert_eq!(rejected, before);
    }
    let command = five_year_sow_command(FarmPlan::Sow {
        plantings: vec![farm::Planting {
            site: cell(3).into(),
            crop: farm::Crop::Grain,
        }],
    });
    for fault in 0..3 {
        let mut stale = game.clone();
        match fault {
            0 => stale.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap(),
            1 => {
                stale.state.players[0].farm = Farm::new()
                    .plan(FarmPlan::Plow {
                        source: PlowSource::Ordinary,
                        cells: vec![cell(2), cell(3)],
                    })
                    .unwrap()
                    .0
            }
            _ => {
                stale.state.players[0].farm = stale.state.players[0]
                    .farm
                    .plan(FarmPlan::Sow {
                        plantings: vec![farm::Planting {
                            site: cell(3).into(),
                            crop: farm::Crop::Grain,
                        }],
                    })
                    .unwrap()
                    .0
            }
        }
        let before = stale.clone();
        assert!(
            stale
                .apply("expired-five-year-grant", command.clone())
                .is_err()
        );
        assert_eq!(stale, before);
    }
}

#[test]
fn cz_five_year_plan_smallholder_and_scarecrow_bonus_each_new_stack() {
    let mut ready = play_fixture_with_owned(
        CardId::FiveYearPlan,
        &[
            CardId::Fieldsman,
            CardId::Woodcutter,
            CardId::Smallholder,
            CardId::Scarecrow,
        ],
    );
    five_year_sow_choice(&mut ready);
    ready.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Grain, 2)]);
    let plantings = vec![farm::Planting {
        site: cell(3).into(),
        crop: farm::Crop::Grain,
    }];
    for (plan, expected) in [
        (
            FarmPlan::Sow {
                plantings: plantings.clone(),
            },
            vec![7],
        ),
        (
            FarmPlan::SowWithSmallholder {
                plantings: plantings.clone(),
            },
            vec![8],
        ),
        (
            FarmPlan::SowWithScarecrow {
                plantings,
                cell: cell(3),
                smallholder: false,
            },
            vec![6, 6],
        ),
    ] {
        let mut game = ready.clone();
        apply(&mut game, five_year_sow_command(plan));
        until(&mut game, settled);
        assert_eq!(
            game.state.players[0]
                .farm
                .field_stacks(cell(3))
                .iter()
                .map(|stack| stack.count)
                .collect::<Vec<_>>(),
            expected
        );
        assert!(game.state.players[0].farm.field_stacks(cell(2)).is_empty());
        assert_eq!(game.state.players[0].farm.claimed_field(), Some(cell(2)));
    }
}

#[test]
fn cz_five_year_plan_claim_preserves_geometry_and_rejects_invalid_saved_markers() {
    let original = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0;
    let claimed = original.claim_field(cell(2)).unwrap();
    assert_eq!(claimed.cell(cell(2)), original.cell(cell(2)));
    assert_eq!(claimed.legal_field_cells(), original.legal_field_cells());
    let extended = claimed
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(3)],
        })
        .expect("claimed land remains a physical neighbor for later plowing")
        .0;
    assert_eq!(extended.fields(), vec![cell(2), cell(3)]);
    assert!(!extended.unused_cells().contains(&cell(2)));
    assert_eq!(extended.empty_fields(), vec![cell(3)]);
    assert!(claimed.return_wagon_fort(&[cell(2)]).is_err());
    for key in ["02", "-1", "15", "3"] {
        let mut invalid = serde_json::to_value(&original).unwrap();
        invalid["purpose_markers"] = serde_json::json!({ key: {"kind": "claimed_field"} });
        assert!(serde_json::from_value::<Farm>(invalid).is_err());
    }
    let planted = original
        .plan(FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell(2).into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    let mut invalid = serde_json::to_value(planted).unwrap();
    invalid["purpose_markers"] = serde_json::json!({ "2": {"kind": "claimed_field"} });
    assert!(serde_json::from_value::<Farm>(invalid).is_err());
}

#[test]
fn cz_five_year_plan_counts_the_physical_occupation_turned_down_by_snitch() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Woodcutter, CardId::Snitch, CardId::FiveYearPlan],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Food, 10)]);
    activate_fixture(&mut game, CardId::Woodcutter);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    short_until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Snitch,
            cost: cards::CostChoice::Resources,
        },
    );
    short_until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Snitch)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Snitch)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::DeactivateOccupation {
                card: CardId::Woodcutter,
                goods: goods(&[(Good::Food, 5)]),
            },
        },
    );
    short_until(&mut game, settled);
    assert!(!game.state.card_table.effect_is_active(CardId::Woodcutter));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    short_until(&mut game, |game| {
        game.state.current_player == Some(0) && settled(game)
    });
    let place = game.legal_actions().into_iter().find(|command|
        matches!(command, Command::Place { player: 0, space, .. } if space == "starting_player")).unwrap();
    apply(&mut game, place);
    short_until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::FiveYearPlan,
            cost: cards::CostChoice::Resources,
        },
    );
    short_until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::FiveYearPlan)
        })
    });
    choose_marker(
        &mut game,
        CardId::FiveYearPlan,
        FarmCardMovement::ClaimField { cell: cell(2) },
    );
    short_until(&mut game, settled);
    assert_eq!(game.state.players[0].farm.claimed_field(), Some(cell(2)));
}

#[test]
fn cz_five_year_plan_normal_madonna_return_keeps_claim_and_replays_public_record() {
    let (mut game, _) = normal_five_year_hand(true);
    let farm_before = game.state.players[0].farm.clone();
    let claimed = farm_before.claimed_field().unwrap();
    for card in [CardId::Beanfield, CardId::MadonnaStatue] {
        normal_five_year_return_until(&mut game, |game| {
            game.state.current_player == Some(0) && settled(game)
                && game.legal_actions().iter().any(|command|
                    matches!(command, Command::Place { player: 0, space, .. } if space == "starting_player"))
        });
        let place = game.legal_actions().into_iter().find(|command|
            matches!(command, Command::Place { player: 0, space, .. } if space == "starting_player")).unwrap();
        apply(&mut game, place);
        normal_five_year_return_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        let cost = if card == CardId::MadonnaStatue {
            cards::CostChoice::ReturnImprovements {
                cards: vec![CardId::FiveYearPlan, CardId::Beanfield],
            }
        } else {
            cards::CostChoice::Resources
        };
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card,
                cost,
            },
        );
        normal_five_year_return_until(&mut game, settled);
    }
    assert_eq!(game.state.players[0].farm, farm_before);
    assert!(!game.state.players[0].farm.empty_fields().contains(&claimed));
    assert!(!game.state.players[0].farm.unused_cells().contains(&claimed));
    assert_eq!(
        game.state.players[0].farm.score(&Inventory::new()).fields,
        -1
    );
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FiveYearPlan)
    );
    assert!(
        !game
            .state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::FiveYearPlan)
    );
    assert!(
        game.state
            .card_table
            .activation(CardId::FiveYearPlan)
            .is_none()
    );
    let saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(saved, game);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FiveYearPlan)
    );
    assert_eq!(game.state.players[0].farm, farm_before);
}

fn normal_five_year_return_until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if condition(game) {
            return;
        }
        assert!(
            game.state.round <= 5,
            "normal Madonna return must finish by round 5: round={}, phase={:?}",
            game.state.round,
            game.state.phase
        );
        apply(game, short_step(game));
    }
    panic!(
        "bounded normal Madonna return did not settle: round={}, phase={:?}, player={:?}",
        game.state.round, game.state.phase, game.state.current_player
    );
}

#[test]
fn cz_five_year_plan_returned_by_an_earlier_extra_improvement_leaves_no_unresolved_claim() {
    for source in [CardId::Businessman, CardId::Merchant] {
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![
                source,
                CardId::Woodcutter,
                CardId::Spices,
                CardId::FiveYearPlan,
                CardId::MadonnaStatue,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell(2)],
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Food, 2), (Good::Grain, 1)]);
        for card in [source, CardId::Woodcutter, CardId::Spices] {
            activate_fixture(&mut game, card);
        }
        let farm_before = game.state.players[0].farm.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        short_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::FiveYearPlan,
                cost: cards::CostChoice::Resources,
            },
        );
        until(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::FiveYearPlan)
            })
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.boundary, Boundary::After);
        assert!(timing.choices.iter().any(|choice| {
            choice.source_card == CardId::FiveYearPlan
                && choice.execution == abilities::Execution::Mandatory
                && matches!(
                    choice.key,
                    BoundaryKey::Ability {
                        ability_index: 0,
                        ..
                    }
                )
        }));
        assert!(!timing.choices.iter().any(|choice| {
            choice.source_card == CardId::FiveYearPlan
                && matches!(
                    choice.key,
                    BoundaryKey::Ability {
                        ability_index: 1,
                        ..
                    }
                )
        }));
        let extra = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == source)
            .expect("extra improvement shares the claim's After window");
        assert_eq!(extra.execution, abilities::Execution::Optional);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: extra.key,
            },
        );
        until(&mut game, |game| {
            game.legal_actions().iter().any(|command| {
                matches!(
                    command,
                    Command::ChooseCard {
                        card: CardId::MadonnaStatue,
                        ..
                    }
                )
            })
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::MadonnaStatue,
                cost: cards::CostChoice::ReturnImprovements {
                    cards: vec![CardId::FiveYearPlan, CardId::Spices],
                },
            },
        );
        let mut completed = false;
        for _ in 0..180 {
            assert_eq!(game.state.players[0].farm, farm_before);
            assert!(!game.state.pending.as_ref().is_some_and(|pending| {
                matches!(
                    pending
                        .granted_action
                        .as_ref()
                        .map(cards::GrantedAction::base_action),
                    Some(cards::GrantedAction::SowFiveYearPlan)
                )
            }));
            if game
                .state
                .card_table
                .activation(CardId::FiveYearPlan)
                .is_none()
            {
                assert!(!game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::FiveYearPlan)
                }));
                if settled(&game) {
                    completed = true;
                    break;
                }
            }
            let command = short_step(&game);
            apply(&mut game, command);
        }
        assert!(
            completed,
            "returned Five Year Plan blocked {source:?}'s continuation"
        );
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::MadonnaStatue)
        );
        assert!(
            !game
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::FiveYearPlan)
        );
        assert!(
            game.state
                .card_table
                .activation(CardId::FiveYearPlan)
                .is_none()
        );
        assert_eq!(game.state.players[0].farm, farm_before);
        assert_eq!(game.state.players[0].farm.empty_fields(), vec![cell(2)]);
        assert!(game.state.players[0].card_crops.goods().is_empty());
        assert!(
            !game
                .state
                .lifecycle_trace
                .iter()
                .any(|event| matches!(event.operation.target.as_str(), "field-claim" | "crop-sow"))
        );
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[
                (Good::Food, if source == CardId::Merchant { 1 } else { 2 }),
                (Good::Grain, 1)
            ])
        );
    }
}
