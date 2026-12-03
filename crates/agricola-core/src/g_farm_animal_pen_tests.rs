use super::*;
use farm::{Animal, AnimalPen, AnimalPlacement, CellId, Crop, Farm, FarmPlan, Planting};

fn cell(id: u8) -> CellId {
    CellId::try_from(id).unwrap()
}
fn placed(id: u8, animal: Animal, count: u32) -> AnimalPlacement {
    AnimalPlacement {
        pen: AnimalPen::FarmCell { cell: cell(id) },
        animal,
        count,
    }
}

#[test]
fn g_farm_animal_cards_execute_printed_contracts() {
    for (id, cost, occupations) in [
        (108070, goods(&[(Good::Wood, 3)]), 1),
        (108071, goods(&[(Good::Clay, 1)]), 0),
        (108108, goods(&[]), 0),
    ] {
        let d = cards::card(CardId::try_from(id).unwrap()).expect("G animal habitat executes");
        assert_eq!(d.cost, cards::CardCost::Resources { goods: cost });
        assert_eq!(d.printed_points, 0);
        assert_eq!(
            d.prerequisite,
            if occupations == 0 {
                cards::Prerequisite::None
            } else {
                cards::Prerequisite::Occupations {
                    minimum: occupations,
                }
            }
        );
    }
}

#[test]
fn g_corral_tracks_current_physical_empty_fields_and_scores_each_occupied_field() {
    let farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3), cell(6), cell(7)],
        })
        .unwrap()
        .0;
    let owned = [CardId::Corral];
    let pens = cards::animal_capacities(&farm, &owned).unwrap();
    assert!(
        pens.iter()
            .any(|pen| pen.pen == placed(2, Animal::Sheep, 1).pen)
    );
    assert!(
        !pens
            .iter()
            .any(|pen| pen.pen == placed(3, Animal::Sheep, 1).pen)
    );
    let housing = [placed(2, Animal::Sheep, 2), placed(6, Animal::Cattle, 1)];
    let inventory = livestock::validate_animal_layout(&pens, &housing).unwrap();
    assert!(
        livestock::validate_animal_layout(
            &pens,
            &[placed(2, Animal::Sheep, 1), placed(2, Animal::Cattle, 1)]
        )
        .is_err()
    );
    let score = cards::evaluate_end_score(
        &cards::ScoreContext {
            players: &[cards::ScorePlayerContext {
                hand_size: 0,
                family_members: 2,
                external_crops: Inventory::new(),
                worked_people_in_round14: 0,
                goods_harvested_in_round14: 0,
                mastermind_bonus_icon_plays: 0,
                farm: &farm,
                inventory: &inventory,
                housing: &housing,
                owned_cards: &owned,
                played_cards: &[(CardId::Corral, 1)],
            }],
            card_animal_states: &[],
        },
        0,
        cards::BaseScore {
            farm: farm.score(&inventory),
            family: 0,
            begging: 0,
            animals: 0,
        },
    )
    .unwrap();
    assert_eq!(score.cards, 2);
    assert_eq!(farm.pastures().len(), 0);
    let combined =
        cards::animal_capacities(&farm, &[CardId::Corral, CardId::CowBell, CardId::Sheepdog])
            .unwrap();
    let corral = combined
        .iter()
        .find(|pen| pen.pen == placed(2, Animal::Sheep, 1).pen)
        .unwrap();
    assert_eq!(corral.sharing, farm::AnimalSharing::SingleSpecies);
    assert_eq!(corral.constraint, None);
    let planted = farm
        .plan(FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell(2).into(),
                crop: Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    assert!(
        livestock::validate_animal_layout(
            &cards::animal_capacities(&planted, &owned).unwrap(),
            &housing
        )
        .is_err()
    );
    let expanded = Farm::new()
        .plan(FarmPlan::Build {
            rooms: vec![cell(6)],
            stables: vec![],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3), cell(7)],
        })
        .unwrap()
        .0;
    assert!(
        cards::animal_capacities(&expanded, &owned)
            .unwrap()
            .iter()
            .any(|pen| pen.pen == placed(7, Animal::Sheep, 1).pen)
    );
}

#[test]
fn g_unused_animal_cells_share_geometry_and_cow_limit_in_every_housing_path() {
    let farm = Farm::new();
    let pens = cards::animal_capacities(
        &farm,
        &[CardId::CowBell, CardId::Sheepdog, CardId::AnimalTamer],
    )
    .unwrap();
    let cells: Vec<_> = pens
        .iter()
        .filter(|pen| matches!(pen.pen, AnimalPen::FarmCell { .. }))
        .collect();
    assert_eq!(cells.len(), 13);
    assert!(cells.iter().all(|pen| pen.capacities == [2, 0, 2]));
    assert_eq!(farm.unused_cells().len(), 13);
    let house = pens
        .iter()
        .find(|pen| matches!(pen.pen, AnimalPen::House {}))
        .unwrap();
    assert_eq!(house.capacities, [2, 0, 0]);
    assert!(
        livestock::validate_animal_layout(
            &pens,
            &[
                placed(2, Animal::Cattle, 2),
                placed(3, Animal::Cattle, 2),
                placed(4, Animal::Cattle, 1)
            ]
        )
        .is_err()
    );
    assert!(
        livestock::validate_animal_layout(
            &pens,
            &[placed(2, Animal::Cattle, 2), placed(2, Animal::Sheep, 2)]
        )
        .is_ok()
    );
    assert!(
        livestock::validate_animal_layout(
            &pens,
            &[placed(2, Animal::Cattle, 3), placed(2, Animal::Sheep, 1)]
        )
        .is_err()
    );
    let inventory = goods(&[(Good::Cattle, 6), (Good::Sheep, 4)]);
    let best = livestock::recommend_housing(&pens, &inventory).unwrap();
    assert_eq!(best.released, goods(&[(Good::Cattle, 2)]));
    let cow_only = cards::animal_capacities(&farm, &[CardId::CowBell]).unwrap();
    assert_eq!(
        livestock::recommend_housing(&cow_only, &goods(&[(Good::Cattle, 6)]))
            .unwrap()
            .released,
        goods(&[(Good::Cattle, 1)])
    );
    let small = goods(&[(Good::Cattle, 5)]);
    let plans = livestock::legal_housing_plans(&pens, &small);
    assert!(!plans.is_empty());
    assert!(
        plans
            .iter()
            .all(|plan| livestock::validate_housing(&pens, &small, plan).is_ok())
    );
    assert!(
        plans
            .iter()
            .all(|plan| plan.released.get(&Good::Cattle).copied().unwrap_or(0) >= 1)
    );
}

fn activate(game: &mut Game, cards: &[CardId]) {
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = cards.to_vec();
    game.state.card_table = CardTable::new(hands).unwrap();
    for &card in cards {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Food, 100)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-pens-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn advance_to(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..180 {
        if stop(game) {
            return;
        }
        apply(game, Command::Advance);
    }
    panic!("animal habitat boundary did not appear");
}

#[test]
fn g_sheepdog_has_one_live_card_food_requirement_and_ordinary_shortage() {
    for (owned, incoming) in [
        (CardId::HouseGoat, CardId::Sheepdog),
        (CardId::Sheepdog, CardId::HouseGoat),
    ] {
        let mut game = Game::new(7, 0).unwrap();
        activate(&mut game, &[owned]);
        assert!(
            cards::plan_play(
                incoming,
                &cards::PlayPlanContext {
                    owned_cards: &[owned],
                    occupations: 0,
                    other_player_occupations: &[0; 4],
                    farm: Default::default(),
                    occupation_food_cost: None,
                    round: 1
                },
                CostChoice::Resources
            )
            .is_err()
        );
    }
    let mut game = Game::new(7, 0).unwrap();
    activate(&mut game, &[CardId::Sheepdog]);
    assert_eq!(game.feeding_required(0), 5);
    assert_eq!(game.feeding_required(1), 4);
    let requirement = &game.card_feeding_requirements(0)[0];
    assert_eq!(requirement.food, 1);
    assert_eq!(
        requirement.source,
        game.state
            .card_table
            .rule_source(0, CardId::Sheepdog)
            .unwrap()
    );
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    game.state.players[0].inventory = goods(&[(Good::Food, 4)]);
    advance_to(&mut game, |game| game.feeding_observation().is_some());
    let observation = game.feeding_observation().unwrap();
    assert_eq!(observation.required, 5);
    assert_eq!(
        observation
            .members
            .iter()
            .map(|member| member.food)
            .sum::<u32>(),
        4
    );
    assert_eq!(
        observation.card_requirements,
        game.card_feeding_requirements(0)
    );
    let before = game.state.clone();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let command = Command::Feed { player: 0, food: 4 };
    let receipt = game.apply("dog-feed", command.clone()).unwrap();
    assert_eq!(game.apply("dog-feed", command.clone()).unwrap(), receipt);
    assert_eq!(saved.apply("dog-feed", command).unwrap(), receipt);
    advance_to(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
    });
    advance_to(&mut saved, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
    });
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].begging, 1);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

fn ready(game: &Game) -> bool {
    game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..220 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["forest", "clay_pit", "reed_bank", "fishing", "traveling_players", "day_laborer", "grain_seeds", "p5_reed_stone_wood", "p5_wood_4", "p5_clay_3"].contains(&space.as_str()))).cloned())
            .or_else(|| game.recommend()).expect("normal habitat game continues");
        apply(game, command);
    }
    panic!("normal habitat boundary did not appear");
}
#[test]
fn g_sheepdog_normal_hand_housing_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..3000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Sheepdog)
                && Game::with_decks(seed, 0, decks.clone())
                    .unwrap()
                    .round_order[0]
                    == "sheep"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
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
                    card: CardId::Sheepdog,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Sheepdog,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, ready);
    let second = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 0, worker: 1, space } if ["clay_pit", "reed_bank", "fishing", "traveling_players", "day_laborer", "grain_seeds", "p5_reed_stone_wood", "p5_wood_4", "p5_clay_3"].contains(&space.as_str()))).unwrap();
    apply(&mut game, second);
    drive(&mut game, |game| game.state.round == 2 && ready(game));
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sheep".into(),
        },
    );
    drive(&mut game, |game| game.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
    let plan = livestock::HousingPlan {
        placements: vec![placed(14, Animal::Sheep, 2)],
        released: Inventory::new(),
    };
    let command = Command::ChooseHousing { player: 0, plan };
    assert!(!game.legal_actions().contains(&command));
    let domain = game.observe(0).unwrap().housing_domain.unwrap();
    assert!(domain.capacities.iter().any(|capacity| {
        capacity.pen == AnimalPen::FarmCell { cell: cell(14) }
            && capacity.capacity_for(Animal::Sheep) >= 2
    }));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let receipt = game.apply("normal-dog-housing", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-dog-housing", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(
        restored
            .apply("normal-dog-housing", command.clone())
            .unwrap(),
        receipt
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    drive(&mut restored, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].farm.unused_cells().len(), 13);
    let mut resumed: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    resumed.validate().unwrap();
    let after = resumed.clone();
    assert_eq!(
        resumed.apply("normal-dog-housing", command).unwrap(),
        receipt
    );
    assert_eq!(resumed, after);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
