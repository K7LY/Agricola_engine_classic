use super::*;
use farm::{CellId, Crop, Farm, FarmPlan, Planting};

fn active(cards: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = cards.to_vec();
    game.state.card_table = CardTable::new(hands).unwrap();
    for &card in cards {
        let farm = game.card_farm_facts(0);
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &goods(&[
                    (Good::Food, 100),
                    (Good::Wood, 100),
                    (Good::Clay, 100),
                    (Good::Stone, 100),
                ]),
                CostChoice::Resources,
                card_table::CardPlayConditions {
                    occupation_food_cost: Some(0),
                    farm,
                    owner_on_fishing: false,
                },
                1,
            )
            .unwrap_or_else(|error| panic!("fixture prepare {card:?}: {error}; prerequisite={:?} empty_crop_fields={} occupations={}",
                cards::card(card).unwrap().prerequisite, farm.empty_crop_fields,
                game.state.card_table.occupation_count(0).unwrap()));
        let event = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
            .unwrap_or_else(|error| {
                panic!(
                    "fixture commit {card:?}: {error}; prerequisite={:?} empty_crop_fields={}",
                    cards::card(card).unwrap().prerequisite,
                    farm.empty_crop_fields
                )
            });
    }
    game
}
fn cell(n: u8) -> CellId {
    CellId::try_from(n).unwrap()
}
#[test]
fn g_horse_barn_bonus_matches_crop_caps_two_and_excludes_card_sites() {
    let card = CardId::try_from(108084).unwrap();
    let game = active(&[CardId::Academic, card, CardId::Beanfield]);
    let farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3), cell(7)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(6), cell(8)],
        })
        .unwrap()
        .0;
    let plan = FarmPlan::Sow {
        plantings: vec![
            Planting {
                site: cell(3).into(),
                crop: Crop::Grain,
            },
            Planting {
                site: cell(7).into(),
                crop: Crop::Vegetable,
            },
            Planting {
                site: crop_fields::SowSite::Card {
                    card: CardId::Beanfield,
                    slot: 0,
                },
                crop: Crop::Vegetable,
            },
        ],
    };
    let (after, cost, outcome) = game.plan_farm_with_crops(0, &farm, &plan, None).unwrap();
    assert_eq!(
        after.crops(),
        goods(&[(Good::Grain, 4), (Good::Vegetable, 4)])
    );
    assert_eq!(outcome.unwrap().card_crops.vegetable_count(), 2);
    assert_eq!(cost, goods(&[(Good::Grain, 1), (Good::Vegetable, 2)]));
}
#[test]
fn g_crop_bonus_printed_contracts_and_live_source_selection() {
    let dunghill = CardId::try_from(108072).unwrap();
    let seasonal = CardId::try_from(108104).unwrap();
    for (card, cost, occupations) in [
        (dunghill, goods(&[(Good::Wood, 1)]), 2),
        (CardId::try_from(108084).unwrap(), Inventory::new(), 1),
        (seasonal, Inventory::new(), 1),
    ] {
        let definition = cards::card(card).unwrap();
        assert_eq!(definition.kind, cards::CardKind::MinorImprovement);
        assert_eq!(definition.cost, cards::CardCost::Resources { goods: cost });
        assert_eq!(
            definition.prerequisite,
            cards::Prerequisite::Occupations {
                minimum: occupations
            }
        );
        assert_eq!(definition.printed_points, 0);
    }
    let d = cards::card(dunghill).expect("Dunghill executes");
    assert_eq!(d.printed_points, 0);
    assert_eq!(
        d.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1)])
        }
    );
    assert_eq!(
        serde_json::to_value(d.abilities[0].execution).unwrap(),
        "optional"
    );
    let s = cards::card(seasonal).expect("Seasonal Plants executes");
    assert_eq!(
        serde_json::to_value(s.abilities[0].execution).unwrap(),
        "mandatory"
    );
    assert_eq!(
        serde_json::to_value(&s.abilities[0].condition).unwrap()["rounds"],
        serde_json::json!([2, 4, 6, 8, 10, 12, 14])
    );
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-crop-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
#[track_caller]
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..400 {
        if stop(game) {
            return;
        }
        let command=game.legal_actions().into_iter().find(|c| matches!(c,Command::FinishTiming {..}|Command::FinishAction {..}))
            .or_else(||game.legal_actions().into_iter().find(|c| matches!(c,Command::Place {space,..} if !["starting_player","grain_seeds","plow_field","sow_and_bake"].contains(&space.as_str()))))
            .or_else(||game.recommend()).expect("bounded crop mechanism continues");
        apply(game, command);
    }
    let timing = game.timing_observation().map(|timing| {
        (
            timing.player,
            timing.operation.target,
            timing.boundary,
            timing
                .choices
                .into_iter()
                .map(|choice| choice.source_card)
                .collect::<Vec<_>>(),
        )
    });
    panic!(
        "crop boundary: round={} phase={:?} pending={:?} next={:?} timing={timing:?} legal={:?} animals={:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|pending| pending.stage),
        game.state
            .lifecycle
            .front()
            .map(|step| (&step.event.operation.target, step.event.boundary)),
        game.legal_actions().into_iter().take(4).collect::<Vec<_>>(),
        [Good::Sheep, Good::Boar, Good::Cattle].map(|good| game.state.players[0]
            .inventory
            .get(&good)
            .copied()
            .unwrap_or(0))
    );
}
fn ready(game: &Game) -> bool {
    game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
fn place(game: &mut Game, worker: usize, space: &str) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
}
#[test]
fn g_seasonal_plants_normal_hand_selects_one_site_save_retry_undo_and_record() {
    let seasonal = CardId::try_from(108104).unwrap();
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..3000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands;
            hands[0].contains(&seasonal) && hands[0].contains(&CardId::Academic)
        })
        .expect("normal hand includes Seasonal Plants and Academic");
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    place(&mut game, 0, "occupation");
    drive(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::Academic,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Academic,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, ready);
    place(&mut game, 1, "starting_player");
    drive(&mut game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ChooseCard {card,..} if *card==seasonal))
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: seasonal,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |g| g.state.round == 2 && ready(g));
    place(&mut game, 0, "grain_seeds");
    drive(&mut game, ready);
    place(&mut game, 1, "plow_field");
    drive(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseFarm {
                    plan: FarmPlan::Plow { .. },
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            player: 0,
            decline_hedge_keeper: false,
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell(2)],
            },
        },
    );
    drive(&mut game, |g| g.state.round == 3 && ready(g));
    place(&mut game, 0, "grain_seeds");
    drive(&mut game, ready);
    place(&mut game, 1, "starting_player");
    drive(&mut game, |g| g.state.round == 4 && ready(g));
    let before = game.state.clone();
    place(&mut game, 0, "sow_and_bake");
    drive(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseFarm {
                    plan: FarmPlan::Sow { .. },
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            player: 0,
            decline_hedge_keeper: false,
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell(2).into(),
                    crop: Crop::Grain,
                }],
            },
        },
    );
    drive(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == seasonal))
    });
    let command=game.legal_actions().into_iter().find(|c|matches!(c,Command::ChooseEffectOption {option:EffectOption::PlaceCrops {stacks},..} if stacks.len()==1)).unwrap();
    if let Command::ChooseEffectOption {
        player,
        key,
        option: EffectOption::PlaceCrops { stacks },
    } = &command
    {
        let before_bad = game.clone();
        assert!(
            game.apply(
                "seasonal-two",
                Command::ChooseEffectOption {
                    player: *player,
                    key: *key,
                    option: EffectOption::PlaceCrops {
                        stacks: vec![stacks[0], stacks[0]]
                    }
                }
            )
            .is_err()
        );
        assert!(
            game == before_bad,
            "invalid crop selection changed the game"
        );
    }
    let value = serde_json::to_value(&game).unwrap();
    let mut restored: Game = serde_json::from_value(value).unwrap();
    restored.validate().unwrap();
    let receipt = game.apply("seasonal-one", command.clone()).unwrap();
    assert_eq!(
        game.apply("seasonal-one", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(restored.apply("seasonal-one", command).unwrap(), receipt);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(
        game == restored,
        "save continuation changed the complete game"
    );
    assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 4);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    strict_replay(&game);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_dunghill_species_count_excludes_depicted_animals_and_includes_card_crops() {
    let dunghill = CardId::try_from(108072).unwrap();
    let mut game = active(&[CardId::Academic, dunghill, CardId::Beanfield, CardId::Copse]);
    let farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3)],
        })
        .unwrap()
        .0;
    let plan = FarmPlan::Sow {
        plantings: vec![
            Planting {
                site: cell(2).into(),
                crop: Crop::Grain,
            },
            Planting {
                site: crop_fields::SowSite::Card {
                    card: CardId::Beanfield,
                    slot: 0,
                },
                crop: Crop::Vegetable,
            },
            Planting {
                site: crop_fields::SowSite::Card {
                    card: CardId::Copse,
                    slot: 0,
                },
                crop: Crop::Wood,
            },
        ],
    };
    let (farm, _, outcome) = game.plan_farm_crop_body(0, &farm, &plan, None).unwrap();
    game.state.players[0].farm = farm;
    game.state.players[0].card_crops = outcome.unwrap().card_crops;
    place(&mut game, 0, "plow_field");
    drive(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseFarm {
                    plan: FarmPlan::Plow { .. },
                    ..
                }
            )
        })
    });
    let command=game.legal_actions().into_iter().find(|c|matches!(c,Command::ChooseFarm {plan:FarmPlan::Plow {cells,..},..} if cells==&vec![cell(4)])).unwrap();
    apply(&mut game, command);
    drive(&mut game, ready);
    let operation = game
        .state
        .trace
        .iter()
        .rev()
        .find_map(|e| e.operation.clone())
        .unwrap();
    for (animals, maximum) in [
        (vec![], None),
        (vec![(Good::Sheep, 1)], None),
        (vec![(Good::Sheep, 1), (Good::Boar, 1)], Some(1)),
        (
            vec![(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)],
            Some(2),
        ),
    ] {
        game.state.players[0].inventory = animals.into_iter().collect();
        let quote =
            game.crop_bonus_choices(0, &operation, cards::CropBonusRule::PlantedByAnimalSpecies);
        assert_eq!(quote.as_ref().map(|(_, maximum)| *maximum), maximum);
        if let Some((stacks, _)) = quote {
            assert_eq!(stacks.len(), 3);
            assert_eq!(
                stacks
                    .iter()
                    .filter(|s| matches!(s, crop_fields::CropStackRef::Card { .. }))
                    .count(),
                2
            );
        }
    }
}

#[test]
fn g_dunghill_final_printing_has_zero_points_in_actual_outcome() {
    let dunghill = CardId::try_from(108072).unwrap();
    let game = active(&[CardId::Academic, dunghill]);
    assert_eq!(game.calculate_outcome().scores[0].cards, 0);
    assert_eq!(cards::card(dunghill).unwrap().printed_points, 0);
}

#[test]
fn g_dunghill_three_species_cannot_select_two_slots_on_the_same_physical_acreage_card() {
    let dunghill = CardId::try_from(108072).unwrap();
    let mut game = active(&[CardId::Academic, dunghill, CardId::Acreage]);
    game.state.players[0].inventory = goods(&[
        (Good::Grain, 2),
        (Good::Food, 30),
        (Good::Sheep, 1),
        (Good::Boar, 1),
        (Good::Cattle, 1),
    ]);
    // A controlled, already housed herd keeps ordinary action settlement from
    // releasing the species before the real harvest-start decision is reached.
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(2), cell(3)],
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
            pen: farm::AnimalPen::UnfencedStable { cell: cell(2) },
            animal: farm::Animal::Boar,
            count: 1,
        },
        farm::AnimalPlacement {
            pen: farm::AnimalPen::UnfencedStable { cell: cell(3) },
            animal: farm::Animal::Cattle,
            count: 1,
        },
    ];
    crate::set_current_round_space_for_test(&mut game, "sow_and_bake");
    place(&mut game, 0, "sow_and_bake");
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Sow { .. },
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            player: 0,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            plan: FarmPlan::Sow {
                plantings: vec![0, 1]
                    .into_iter()
                    .map(|slot| Planting {
                        site: crop_fields::SowSite::Card {
                            card: CardId::Acreage,
                            slot,
                        },
                        crop: Crop::Grain,
                    })
                    .collect(),
            },
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        [Good::Sheep, Good::Boar, Good::Cattle].map(|good| game.state.players[0]
            .inventory
            .get(&good)
            .copied()
            .unwrap_or(0)),
        [1, 1, 1]
    );
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    apply(&mut game, Command::Advance);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == dunghill)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == dunghill)
        .unwrap()
        .key;
    let stacks = game
        .harvest_sources(0)
        .into_iter()
        .filter(|reference| {
            matches!(
                reference,
                crop_fields::CropStackRef::Card {
                    card: CardId::Acreage,
                    ..
                }
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(stacks.len(), 2);
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::PlaceCrops {
            stacks: stacks.clone(),
        },
    };
    assert!(
        !game.legal_actions().contains(&command),
        "one physical card is one Dunghill target"
    );
    let before = game.clone();
    assert!(game.apply("dunghill-same-card-twice", command).is_err());
    assert!(
        game == before,
        "same-card duplicate rejection changed the game"
    );
    assert!(game.legal_actions().contains(&Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::PlaceCrops {
            stacks: vec![stacks[0]]
        }
    }));
}

fn replay_matches(record: &GameRecord, expected: &Game) {
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == expected.state,
        "replay changed raw State"
    );
    assert!(
        replay.record() == *record,
        "replay changed the whole input public record"
    );
    for viewer in 0..PLAYER_COUNT {
        let mut live = expected.observe(viewer).unwrap();
        let mut restored = replay.game().observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        restored.undo_available_for = None;
        restored.undo_barrier_warning = None;
        assert!(
            serde_json::to_value(live).unwrap() == serde_json::to_value(restored).unwrap(),
            "viewer {viewer}: replay changed the complete observation"
        );
    }
}

fn strict_replay(game: &Game) {
    replay_matches(&game.record(), game);
}

fn natural_card_choice(game: &mut Game, card: CardId) {
    drive(game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(command,
        Command::ChooseCard { card: candidate, .. } if *candidate == card)
        })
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
fn g_seasonal_actual_undo_before_acreage_play_preserves_public_replay_of_crop_selection() {
    let seasonal = CardId::try_from(108104).unwrap();
    let decks = vec![Deck::E, Deck::G, Deck::K];
    let seed = (0..50_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands;
            [CardId::Academic, seasonal, CardId::Acreage]
                .iter()
                .all(|card| hands[0].contains(card))
        })
        .expect("natural E/G/K deal has the three source cards");
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    place(&mut game, 0, "occupation");
    natural_card_choice(&mut game, CardId::Academic);
    drive(&mut game, ready);
    place(&mut game, 1, "starting_player");
    natural_card_choice(&mut game, seasonal);
    drive(&mut game, |game| game.state.round == 2 && ready(game));
    let before_card = game.state.clone();
    let mut control = game.clone();
    place(&mut game, 0, "starting_player");
    natural_card_choice(&mut game, CardId::Acreage);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let first_activation = game
        .state
        .card_table
        .activation(CardId::Acreage)
        .unwrap()
        .event_id;
    strict_replay(&game);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before_card,
        "real card-play Undo changed State"
    );
    let before_sow = acreage_seasonal_tail(&mut game, seasonal);
    acreage_seasonal_tail(&mut control, seasonal);
    assert_ne!(
        game.state
            .card_table
            .activation(CardId::Acreage)
            .unwrap()
            .event_id,
        first_activation
    );
    game.validate().unwrap();
    let record = game.record();
    let control_record = control.record();
    assert_eq!(
        record.commands.len(),
        control_record.commands.len(),
        "surviving decision count"
    );
    for (index, (actual, expected)) in record
        .commands
        .iter()
        .zip(&control_record.commands)
        .enumerate()
    {
        assert!(
            actual.command == expected.command && actual.source == expected.source,
            "public decision {index} differs: live={} control={}",
            serde_json::to_string(actual).unwrap(),
            serde_json::to_string(expected).unwrap()
        );
    }
    replay_matches(&record, &control);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before_sow,
        "last real Undo changed pre-sow State"
    );
}

fn acreage_seasonal_tail(game: &mut Game, seasonal: CardId) -> State {
    place(game, 0, "starting_player");
    natural_card_choice(game, CardId::Acreage);
    drive(game, ready);
    place(game, 1, "grain_seeds");
    drive(game, |game| game.state.round == 3 && ready(game));
    place(game, 0, "day_laborer");
    drive(game, ready);
    let filler = game
        .legal_actions()
        .into_iter()
        .find(|command| match command {
            Command::Place {
                player: 0,
                worker: 1,
                space,
            } => game.state.spaces.iter().any(|candidate| {
                candidate.id == *space
                    && (!candidate.refill.is_empty() || !candidate.immediate.is_empty())
                    && !["sheep", "boar", "cattle"].contains(&space.as_str())
            }),
            _ => false,
        })
        .expect("an actually vacant ordinary goods action");
    apply(game, filler);
    drive(game, |game| game.state.round == 4 && ready(game));
    let before_sow = game.state.clone();
    place(game, 0, "sow_and_bake");
    drive(game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Sow { .. },
                    ..
                }
            )
        })
    });
    apply(
        game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            player: 0,
            decline_hedge_keeper: false,
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: crop_fields::SowSite::Card {
                        card: CardId::Acreage,
                        slot: 0,
                    },
                    crop: Crop::Grain,
                }],
            },
        },
    );
    drive(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == seasonal)
        })
    });
    let command = game.legal_actions().into_iter().find(|command| matches!(command,
        Command::ChooseEffectOption { option: EffectOption::PlaceCrops { stacks }, .. }
            if stacks.len() == 1 && matches!(stacks[0], crop_fields::CropStackRef::Card { card: CardId::Acreage, .. }))).unwrap();
    apply(game, command);
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Grain, 4)])
    );
    before_sow
}

fn farm_command(plan: FarmPlan) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 0,
        decline_hedge_keeper: false,
        wood_carver: None,
        renovation_cost: None,
        room_costs: vec![],
        plan,
    }
}

#[track_caller]
fn fixture_sow(game: &mut Game, plan: FarmPlan) {
    crate::set_current_round_space_for_test(game, "sow_and_bake");
    place(game, 0, "sow_and_bake");
    drive(game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.player == 0
                && pending.space == "sow_and_bake"
                && pending.stage == Stage::ActionChoice
        }) && game.state.lifecycle.is_empty()
    });
    let command = farm_command(plan.clone());
    let legal = game.legal_actions();
    assert!(
        legal.contains(&command),
        "fixture sow not offered: round={} pending={:?} requested={plan:?} inventory={:?} active_fields={:?} quote={:?} sow_candidate={} matching_choices={:?} similar={:?}",
        game.state.round,
        game.state.pending.as_ref().map(|pending| pending.stage),
        game.state.players[0].inventory,
        game.active_card_cultivations(0),
        game.plan_farm_with_crops(0, &game.state.players[0].farm, &plan, None)
            .map(|(_, cost, _)| cost),
        game.legal_sow_plans(0, &game.state.players[0].inventory, None)
            .contains(&plan),
        game.farm_choices(0, "sow_and_bake")
            .into_iter()
            .filter(|choice| choice.plan == plan)
            .collect::<Vec<_>>(),
        legal
            .iter()
            .filter(|candidate| matches!(candidate,
            Command::ChooseFarm { plan: FarmPlan::SowWithScarecrow { plantings, .. }, .. }
                if plantings.len() == plan.sow_plantings().unwrap().len()))
            .take(3)
            .collect::<Vec<_>>()
    );
    apply(game, command);
}

fn stack_count(game: &Game, reference: crop_fields::CropStackRef) -> u32 {
    match reference {
        crop_fields::CropStackRef::Farm { cell, stack, .. } => {
            game.state.players[0]
                .farm
                .field_stacks(cell)
                .iter()
                .find(|current| current.id == stack)
                .unwrap()
                .count
        }
        crop_fields::CropStackRef::Card { card, stack, .. } => {
            game.state.players[0].card_crops.stacks()[&card]
                .values()
                .find(|current| current.id == stack)
                .unwrap()
                .count
        }
    }
}

fn bonus_command(game: &Game, card: CardId, stacks: Vec<crop_fields::CropStackRef>) -> Command {
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == card)
        .unwrap()
        .key;
    Command::ChooseEffectOption {
        player: timing.player,
        key,
        option: EffectOption::PlaceCrops { stacks },
    }
}

fn reject(game: &mut Game, request: &str, command: Command) {
    let before = game.clone();
    assert!(game.apply(request, command).is_err());
    assert!(
        *game == before,
        "rejected crop choice changed the complete game"
    );
}

fn commit_bonus(game: &mut Game, card: CardId, stacks: Vec<crop_fields::CropStackRef>) {
    let inventory = game.state.players[0].inventory.clone();
    let all = game.harvest_sources(0);
    let counts = all
        .iter()
        .map(|&reference| stack_count(game, reference))
        .collect::<Vec<_>>();
    let command = bonus_command(game, card, stacks.clone());
    let receipt = game.apply("selected-crop-bonus", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("selected-crop-bonus", command).unwrap(), receipt);
    assert!(*game == once, "selected crop retry changed the game");
    drive(game, |game| {
        game.state
            .lifecycle
            .front()
            .is_some_and(|step| matches!(step.effect, rounds::LifecycleEffect::PlaceCrops { .. }))
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(restored == *game, "before-Body snapshot changed the game");
    let body = game.apply("selected-crop-body", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("selected-crop-body", Command::Advance).unwrap(),
        body
    );
    assert!(*game == once, "crop Body retry changed the game");
    assert_eq!(
        restored
            .apply("selected-crop-body", Command::Advance)
            .unwrap(),
        body
    );
    assert!(
        restored == *game,
        "saved crop Body changed the complete game"
    );
    for (reference, count) in all.into_iter().zip(counts) {
        assert_eq!(
            stack_count(game, reference),
            count + u32::from(stacks.contains(&reference))
        );
    }
    assert_eq!(game.state.players[0].inventory, inventory);
    let source = game.state.card_table.rule_source(0, card).unwrap();
    let placements = game.state.lifecycle_trace.iter().filter(|entry| entry.boundary.is_none()
        && matches!(&entry.result, Some(LifecycleResult::CropPlacement { source: actual, stacks: selected, amount: 1, .. })
            if actual.source == source && selected == &stacks)).count();
    assert_eq!(placements, 1);
}

#[test]
fn g_horse_barn_actual_sow_counts_orthogonal_stables_caps_two_and_preserves_paired_seeds() {
    let horse = CardId::try_from(108084).unwrap();
    for (stables, fenced, paired) in [
        (vec![], false, false),
        (vec![2], false, false),
        (vec![2, 6], false, false),
        (vec![2, 6, 8], false, false),
        (vec![3], false, false),
        (vec![2], true, false),
        (vec![2, 6], false, true),
    ] {
        for crop in [Crop::Grain, Crop::Vegetable] {
            if paired && crop == Crop::Vegetable {
                continue;
            }
            let mut game = active(&[
                CardId::Academic,
                horse,
                CardId::Acreage,
                CardId::Scarecrow,
                CardId::Copse,
            ]);
            let mut farm = Farm::new()
                .plan(FarmPlan::Plow {
                    source: PlowSource::Ordinary,
                    cells: vec![cell(7)],
                })
                .unwrap()
                .0;
            if !stables.is_empty() {
                farm = farm
                    .plan(FarmPlan::Build {
                        rooms: vec![],
                        stables: stables.iter().map(|&index| cell(index)).collect(),
                    })
                    .unwrap()
                    .0;
            }
            if fenced {
                farm = farm
                    .plan(FarmPlan::Fence {
                        edges: cell(2).edges().to_vec(),
                    })
                    .unwrap()
                    .0;
            }
            game.state.players[0].farm = farm;
            game.state.players[0].inventory =
                goods(&[(crop.good(), if paired { 2 } else { 1 }), (Good::Wood, 2)]);
            let plantings = vec![
                Planting {
                    site: cell(7).into(),
                    crop,
                },
                Planting {
                    site: crop_fields::SowSite::Card {
                        card: CardId::Copse,
                        slot: 0,
                    },
                    crop: Crop::Wood,
                },
            ];
            let plan = if paired {
                FarmPlan::SowWithScarecrow {
                    plantings,
                    cell: cell(7),
                    smallholder: false,
                }
            } else {
                FarmPlan::Sow { plantings }
            };
            let adjacent = stables
                .iter()
                .filter(|&&index| cell(7).neighbors().contains(&cell(index)))
                .count()
                .min(2) as u32;
            let (quote, cost, quote_crops) = game
                .plan_farm_with_crops(0, &game.state.players[0].farm, &plan, None)
                .unwrap();
            let expected = if paired {
                2 * (3 + adjacent)
            } else {
                crop.initial_count() + adjacent
            };
            assert_eq!(quote.crops().get(&crop.good()), Some(&expected));
            let (granted_farm, granted_cost, granted) = game
                .plan_farm_crop_body(
                    0,
                    &game.state.players[0].farm,
                    &plan,
                    Some(&cards::GrantedAction::SowFiveYearPlan),
                )
                .unwrap();
            assert_eq!(granted_cost, cost);
            assert_eq!(
                granted_farm.crops().get(&crop.good()),
                Some(&(expected + if paired { 4 } else { 2 }))
            );
            assert_eq!(
                granted.unwrap().card_crops.goods(),
                goods(&[(Good::Wood, 3)])
            );

            assert_eq!(
                quote_crops.as_ref().unwrap().card_crops.goods(),
                goods(&[(Good::Wood, 3)])
            );
            assert_eq!(
                cost,
                goods(&[
                    (crop.good(), if paired { 2 } else { 1 }),
                    (Good::Wood, if paired { 2 } else { 1 })
                ])
            );
            fixture_sow(&mut game, plan);
            drive(&mut game, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
            assert!(
                game.state.players[0].farm == quote,
                "sow Body differs from geometric quote"
            );
            assert_eq!(
                game.state.players[0].card_crops,
                quote_crops.unwrap().card_crops
            );
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&crop.good())
                    .copied()
                    .unwrap_or(0),
                0
            );
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0),
                if paired { 0 } else { 1 }
            );
            assert_eq!(
                game.state.players[0].farm.field_stacks(cell(7)).len(),
                if paired { 2 } else { 1 }
            );
        }
    }
}

#[test]
fn g_seasonal_mandatory_choice_only_changes_one_new_stack_including_card_wood_and_food() {
    let seasonal = CardId::try_from(108104).unwrap();
    let mut game = active(&[
        CardId::Academic,
        seasonal,
        CardId::Acreage,
        CardId::Scarecrow,
        CardId::Copse,
        CardId::Vineyard,
    ]);
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3)],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Grain, 4), (Good::Wood, 2), (Good::Food, 30)]);
    fixture_sow(
        &mut game,
        FarmPlan::Sow {
            plantings: vec![Planting {
                site: crop_fields::SowSite::Card {
                    card: CardId::Acreage,
                    slot: 0,
                },
                crop: Crop::Grain,
            }],
        },
    );
    drive(&mut game, ready);
    assert_eq!(game.state.round, 1);
    // A generic automatic turn may build a stable with the reserved sowing Wood.
    let filler = game.legal_actions().into_iter().find(|command| matches!(command,
        Command::Place { player: 0, worker: 1, space }
            if ["day_laborer", "fishing", "clay_pit", "reed_bank", "p5_clay_3"].contains(&space.as_str())))
        .expect("an actually vacant goods action that preserves the remaining seeds and Wood");
    apply(&mut game, filler);
    drive(&mut game, |game| game.state.round == 2 && ready(game));
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&3));
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|entry| matches!(&entry.result,
        Some(LifecycleResult::CropPlacement { source, .. }) if source.card() == seasonal))
    );
    let old = game
        .harvest_sources(0)
        .into_iter()
        .find(|reference| {
            matches!(
                reference,
                crop_fields::CropStackRef::Card {
                    card: CardId::Acreage,
                    ..
                }
            )
        })
        .unwrap();
    let old_count = stack_count(&game, old);
    let plan = FarmPlan::SowWithScarecrow {
        cell: cell(2),
        smallholder: false,
        plantings: vec![
            Planting {
                site: cell(2).into(),
                crop: Crop::Grain,
            },
            Planting {
                site: crop_fields::SowSite::Card {
                    card: CardId::Copse,
                    slot: 0,
                },
                crop: Crop::Wood,
            },
            Planting {
                site: crop_fields::SowSite::Card {
                    card: CardId::Acreage,
                    slot: 1,
                },
                crop: Crop::Grain,
            },
            Planting {
                site: crop_fields::SowSite::Card {
                    card: CardId::Vineyard,
                    slot: 0,
                },
                crop: Crop::Food,
            },
        ],
    };
    fixture_sow(&mut game, plan);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == seasonal)
        })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == seasonal)
        .unwrap();
    assert_eq!(choice.execution, abilities::Execution::Mandatory);
    let rule_actions::TimingEffect::ChooseCropBonus { stacks, maximum } = &choice.effect else {
        panic!("crop selection");
    };
    let stacks = stacks.clone();
    assert_eq!(*maximum, 1);
    assert_eq!(stacks.len(), 5);
    assert!(!stacks.contains(&old));
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        0
    );
    reject(
        &mut game,
        "mandatory-crop-cannot-finish",
        Command::FinishTiming { player: 0 },
    );
    let invalid = bonus_command(&game, seasonal, vec![old]);
    reject(&mut game, "old-live-stack-is-not-new", invalid);
    let invalid = bonus_command(&game, seasonal, vec![stacks[0], stacks[0]]);
    reject(&mut game, "duplicate-new-stack", invalid);
    let new_card = stacks
        .iter()
        .copied()
        .find(|reference| matches!(reference, crop_fields::CropStackRef::Card { .. }))
        .unwrap();
    if let crop_fields::CropStackRef::Card {
        card,
        activation_event_id,
        stack,
    } = new_card
    {
        let wrong = crop_fields::CropStackRef::Card {
            card,
            activation_event_id: activation_event_id + 1,
            stack,
        };
        let invalid = bonus_command(&game, seasonal, vec![wrong]);
        reject(&mut game, "wrong-card-activation", invalid);
    }
    for selected in stacks {
        let mut selected_game = game.clone();
        commit_bonus(&mut selected_game, seasonal, vec![selected]);
        assert_eq!(stack_count(&selected_game, old), old_count);
        assert_eq!(
            selected_game
                .state
                .card_table
                .rule_source(0, seasonal)
                .unwrap(),
            game.state.card_table.rule_source(0, seasonal).unwrap()
        );
    }
}

#[test]
fn g_seasonal_and_fieldsman_resolve_in_either_order_on_real_scarecrow_stacks() {
    let seasonal = CardId::try_from(108104).unwrap();
    for fieldsman_first in [true, false] {
        let mut game = active(&[
            CardId::Academic,
            CardId::Fieldsman,
            CardId::Acreage,
            CardId::Scarecrow,
            seasonal,
        ]);
        game.state.round = 2;
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell(2), cell(3)],
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Grain, 2), (Good::Wood, 1)]);
        fixture_sow(
            &mut game,
            FarmPlan::SowWithScarecrow {
                cell: cell(2),
                smallholder: false,
                plantings: vec![Planting {
                    site: cell(2).into(),
                    crop: Crop::Grain,
                }],
            },
        );
        drive(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == seasonal)
                    && timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::Fieldsman)
            })
        });
        let stacks = game.harvest_sources(0);
        assert_eq!(stacks.len(), 2);
        for card in if fieldsman_first {
            [CardId::Fieldsman, seasonal]
        } else {
            [seasonal, CardId::Fieldsman]
        } {
            if card == seasonal {
                let command = bonus_command(&game, seasonal, vec![stacks[0]]);
                apply(&mut game, command);
            } else {
                let timing = game.timing_observation().unwrap();
                let key = timing
                    .choices
                    .iter()
                    .find(|choice| choice.source_card == card)
                    .unwrap()
                    .key;
                apply(&mut game, Command::ChooseEffect { player: 0, key });
            }
            drive(&mut game, |game| {
                game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card != card)
                }) || (game.state.pending.is_none() && game.state.lifecycle.is_empty())
            });
        }
        drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(
            [stack_count(&game, stacks[0]), stack_count(&game, stacks[1])],
            [5, 4]
        );
        assert_eq!(
            game.state.players[0].farm.crops().get(&Good::Grain),
            Some(&9)
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|entry| entry.boundary.is_none()
                    && matches!(&entry.result, Some(LifecycleResult::CropPlacement { source, .. })
                if [CardId::Fieldsman, seasonal].contains(&source.card())))
                .count(),
            2
        );
    }
}

fn dunghill_harvest(species: usize) -> Game {
    let dunghill = CardId::try_from(108072).unwrap();
    let mut game = active(&[
        CardId::Academic,
        dunghill,
        CardId::Acreage,
        CardId::Scarecrow,
        CardId::Copse,
        CardId::Vineyard,
        CardId::SimpleFireplace,
    ]);
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(6), cell(8)],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Grain, 4), (Good::Wood, 2), (Good::Food, 30)]);
    let herd = [
        (Good::Sheep, farm::Animal::Sheep, farm::AnimalPen::House {}),
        (
            Good::Boar,
            farm::Animal::Boar,
            farm::AnimalPen::UnfencedStable { cell: cell(6) },
        ),
        (
            Good::Cattle,
            farm::Animal::Cattle,
            farm::AnimalPen::UnfencedStable { cell: cell(8) },
        ),
    ];
    for (good, animal, pen) in herd.into_iter().take(species) {
        game.state.players[0].inventory.insert(good, 1);
        game.state.players[0].housing.push(farm::AnimalPlacement {
            pen,
            animal,
            count: 1,
        });
    }
    fixture_sow(
        &mut game,
        FarmPlan::SowWithScarecrow {
            cell: cell(2),
            smallholder: false,
            plantings: vec![
                Planting {
                    site: cell(2).into(),
                    crop: Crop::Grain,
                },
                Planting {
                    site: crop_fields::SowSite::Card {
                        card: CardId::Copse,
                        slot: 0,
                    },
                    crop: Crop::Wood,
                },
                Planting {
                    site: crop_fields::SowSite::Card {
                        card: CardId::Acreage,
                        slot: 0,
                    },
                    crop: Crop::Grain,
                },
                Planting {
                    site: crop_fields::SowSite::Card {
                        card: CardId::Acreage,
                        slot: 1,
                    },
                    crop: Crop::Grain,
                },
                Planting {
                    site: crop_fields::SowSite::Card {
                        card: CardId::Vineyard,
                        slot: 0,
                    },
                    crop: Crop::Food,
                },
            ],
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        [Good::Sheep, Good::Boar, Good::Cattle]
            .iter()
            .filter(|good| game.state.players[0]
                .inventory
                .get(good)
                .copied()
                .unwrap_or(0)
                > 0)
            .count(),
        species
    );
    // This controlled setup starts the real field phase with planted sources and
    // a legally housed herd; subsequent choices and conversions are Game actions.
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    apply(&mut game, Command::Advance);
    for _ in 0..200 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == dunghill)
        }) {
            assert!(species >= 2);
            return game;
        }
        if game.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "harvest-field"
                && step.event.boundary == Some(Boundary::During)
        }) {
            assert!(
                species < 2,
                "eligible Dunghill offer was absent at the actual field phase"
            );
            return game;
        }
        let command = game.recommend().unwrap_or(Command::Advance);
        apply(&mut game, command);
    }
    panic!("bounded real Dunghill field phase");
}

#[test]
fn g_dunghill_real_species_thresholds_distinct_targets_and_cooking_revalidate_open_choice() {
    let dunghill = CardId::try_from(108072).unwrap();
    for species in 0..=3 {
        let game = dunghill_harvest(species);
        if species < 2 {
            continue;
        }
        let timing = game.timing_observation().unwrap();
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == dunghill)
            .unwrap();
        assert_eq!(choice.execution, abilities::Execution::Optional);
        let rule_actions::TimingEffect::ChooseCropBonus { stacks, maximum } = &choice.effect else {
            panic!("Dunghill crop targets");
        };
        assert_eq!(*maximum, species - 1);
        assert_eq!(stacks.len(), 6);
        let farm = stacks
            .iter()
            .copied()
            .filter(|reference| matches!(reference, crop_fields::CropStackRef::Farm { .. }))
            .collect::<Vec<_>>();
        let acreage = stacks
            .iter()
            .copied()
            .find(|reference| {
                matches!(
                    reference,
                    crop_fields::CropStackRef::Card {
                        card: CardId::Acreage,
                        ..
                    }
                )
            })
            .unwrap();
        let pair = bonus_command(&game, dunghill, vec![farm[0], acreage]);
        assert_eq!(game.legal_actions().contains(&pair), species == 3);
        if species == 2 {
            let mut selected = game.clone();
            reject(&mut selected, "two-species-two-targets", pair);
            commit_bonus(&mut selected, dunghill, vec![acreage]);
            continue;
        }
        let mut invalid = game.clone();
        let same_field = bonus_command(&invalid, dunghill, farm.clone());
        assert!(!invalid.legal_actions().contains(&same_field));
        reject(&mut invalid, "two-scarecrow-stacks-one-field", same_field);
        let mut mixed = game.clone();
        commit_bonus(&mut mixed, dunghill, vec![farm[0], acreage]);
        let wood = stacks
            .iter()
            .copied()
            .find(|reference| {
                matches!(
                    reference,
                    crop_fields::CropStackRef::Card {
                        card: CardId::Copse,
                        ..
                    }
                )
            })
            .unwrap();
        let food = stacks
            .iter()
            .copied()
            .find(|reference| {
                matches!(
                    reference,
                    crop_fields::CropStackRef::Card {
                        card: CardId::Vineyard,
                        ..
                    }
                )
            })
            .unwrap();
        let mut special = game.clone();
        commit_bonus(&mut special, dunghill, vec![wood, food]);
        let mut cooked = game.clone();
        let before_food = cooked.state.players[0].inventory[&Good::Food];
        let conversion = Command::ConvertCard {
            player: 0,
            card: CardId::SimpleFireplace,
            recipe_index: 3,
            units: 1,
        };
        assert!(cooked.legal_actions().contains(&conversion));
        apply(&mut cooked, conversion);
        drive(&mut cooked, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == dunghill)
            })
        });
        assert_eq!(
            cooked.state.players[0]
                .inventory
                .get(&Good::Cattle)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(
            cooked.state.players[0].inventory[&Good::Food],
            before_food + 3
        );
        assert!(!cooked.legal_actions().contains(&pair));
        reject(&mut cooked, "old-three-species-pair-after-cooking", pair);
        commit_bonus(&mut cooked, dunghill, vec![wood]);
    }
}
