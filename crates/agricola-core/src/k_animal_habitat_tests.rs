use super::*;
use crate::cards::{CardKind, Prerequisite, Target};
use crate::farm::{Animal, AnimalPen, AnimalPlacement, CellId, Farm, FarmPlan};
use crate::livestock::{
    legal_housing_plans, recommend_housing, validate_animal_layout, validate_housing,
};

fn id(value: u32) -> CardId {
    CardId::try_from(value).unwrap()
}

#[test]
fn k_animal_habitats_printed_contracts() {
    for (number, kind, points) in [
        (101120, CardKind::MinorImprovement, 1),
        (101145, CardKind::MinorImprovement, 1),
        (101306, CardKind::Occupation, 0),
    ] {
        let d = cards::card(id(number)).expect("classic K habitat executes");
        assert_eq!((d.kind, d.printed_points), (kind, points));
        if kind == CardKind::MinorImprovement {
            assert_eq!(
                d.cost,
                cards::CardCost::Resources {
                    goods: Inventory::new()
                }
            );
        } else {
            assert_eq!(d.cost, cards::CardCost::OccupationActionFee);
        }
    }
    assert_eq!(
        cards::card(id(101145)).unwrap().prerequisite,
        Prerequisite::Occupations { minimum: 3 }
    );
    assert_eq!(
        cards::card(id(101120)).unwrap().prerequisite,
        Prerequisite::None
    );
    assert_eq!(cards::metadata(id(101306)).min_players, Some(1));
}

#[test]
fn k_animal_habitats_tamer_rooms_are_shared_and_goat_always_blocks_house() {
    let tamer = id(101306);
    let goat = id(101120);
    let farm = Farm::new()
        .plan(FarmPlan::Build {
            rooms: vec![CellId::new(2, 0).unwrap()],
            stables: vec![],
        })
        .unwrap()
        .0;
    let capacities = cards::animal_capacities(&farm, &[tamer]).unwrap();
    let house = &capacities[0];
    assert_eq!(house.capacities, [3; 3]);
    assert!(house.fits([1, 1, 1]));
    assert!(!house.fits([2, 1, 1]));
    let stock = goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]);
    let layout = [Animal::Sheep, Animal::Boar, Animal::Cattle].map(|animal| AnimalPlacement {
        pen: AnimalPen::House {},
        animal,
        count: 1,
    });
    assert_eq!(validate_animal_layout(&capacities, &layout).unwrap(), stock);
    for owned in [[goat, tamer], [tamer, goat]] {
        let blocked = cards::animal_capacities(&farm, &owned).unwrap();
        assert_eq!(blocked[0].capacities, [0; 3]);
        assert!(validate_animal_layout(&blocked, &layout).is_err());
        let plan = recommend_housing(&blocked, &stock).unwrap();
        assert_eq!(plan.released, stock);
        assert!(plan.placements.is_empty());
    }
    assert_eq!(
        cards::animal_capacities(&Farm::new(), &[tamer]).unwrap()[0].maximum(),
        2
    );
}

#[test]
fn k_animal_habitats_forest_is_boar_only_unlimited_and_not_a_farm_pasture() {
    let forest = id(101145);
    let farm = Farm::new();
    for owned in [
        vec![forest],
        vec![forest, CardId::DrinkingTrough, CardId::ShepherdsPipe],
    ] {
        let capacities = cards::animal_capacities(&farm, &owned).unwrap();
        let pen = capacities
            .iter()
            .find(|p| p.pen == AnimalPen::Card { card: forest })
            .unwrap();
        assert_eq!(pen.capacities, [0, u32::MAX, 0]);
        assert!(pen.fits([0, u32::MAX, 0]));
        assert!(!pen.fits([1, 0, 0]));
        assert!(!pen.fits([0, 0, 1]));
        let stock = goods(&[(Good::Boar, u32::MAX)]);
        let plan = recommend_housing(&capacities, &stock).unwrap();
        assert!(plan.released.is_empty());
        assert_eq!(
            validate_housing(&capacities, &stock, &plan).unwrap().housed,
            stock
        );
    }
    assert!(farm.pastures().is_empty());
    assert_eq!(farm.score(&Inventory::new()).pastures, -1);
}

#[test]
fn k_animal_habitats_goat_is_food_provider_without_animal_inventory() {
    let goat = cards::card(id(101120)).unwrap();
    assert_eq!(goat.abilities.len(), 1);
    let a = &goat.abilities[0];
    assert_eq!(a.trigger.target, Target::HarvestFeeding);
    assert_eq!(a.trigger.boundary, Boundary::During);
    assert_eq!(a.selector, cards::Selector::Owner);
    assert_eq!(a.execution, crate::abilities::Execution::Mandatory);
    assert!(goat.conversions.is_empty());
}

#[test]
fn k_animal_habitats_forest_housing_lists_each_count_and_house_species_choice() {
    let capacities = cards::animal_capacities(&Farm::new(), &[CardId::ForestPasture]).unwrap();
    let stock = goods(&[(Good::Sheep, 1), (Good::Boar, 64), (Good::Cattle, 1)]);
    let plans = legal_housing_plans(&capacities, &stock);
    assert_eq!(plans.len(), 259);
    for (index, plan) in plans.iter().enumerate() {
        validate_housing(&capacities, &stock, plan).unwrap();
        assert!(!plans[..index].contains(plan));
    }
    for housed in 0..=64 {
        assert!(plans.iter().any(|plan| {
            plan.placements
                .iter()
                .all(|placement| matches!(placement.pen, AnimalPen::Card { .. }))
                && plan
                    .placements
                    .iter()
                    .map(|placement| placement.count)
                    .sum::<u32>()
                    == housed
                && plan.released.get(&Good::Boar).copied().unwrap_or(0) == 64 - housed
        }));
    }
    let mut recommendation = recommend_housing(&capacities, &stock).unwrap();
    recommendation
        .placements
        .sort_by_key(|placement| (placement.pen, placement.animal));
    assert!(plans.contains(&recommendation));
    assert_eq!(
        validate_housing(&capacities, &stock, &recommendation)
            .unwrap()
            .housed
            .values()
            .sum::<u32>(),
        65
    );
}

fn apply(game: &mut Game, command: Command) {
    let operation = format!("k-habitat-{}", game.ledger.len());
    game.apply(&operation, command).unwrap();
}
fn settle(game: &mut Game) {
    for _ in 0..150 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|c| c.execution == crate::abilities::Execution::Mandatory)
                .map(|c| Command::ChooseEffect {
                    player: timing.player,
                    key: c.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: timing.player,
                })
        } else {
            Command::Advance
        };
        apply(game, command);
    }
    panic!("habitat action did not settle");
}
fn activate(game: &mut Game, card: CardId) {
    let fee = (cards::metadata(card).kind == CardKind::Occupation).then_some(0);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            card,
            &game.state.players[0].inventory,
            cards::CostChoice::Resources,
            fee,
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}
fn fixture(cards: Vec<CardId>, round: u8) -> Game {
    let mut game = Game::new(17, 0).unwrap();
    game.state.round = round;
    game.state.card_table =
        card_table::CardTable::new([cards, vec![], vec![], vec![], vec![]]).unwrap();
    game
}

#[test]
fn k_animal_habitats_goat_play_reopens_existing_pet_housing_and_saves_release() {
    let mut game = fixture(vec![CardId::HouseGoat, CardId::AnimalTamer], 1);
    activate(&mut game, CardId::AnimalTamer);
    game.state.players[0].inventory.insert(Good::Sheep, 1);
    game.state.players[0].housing = vec![AnimalPlacement {
        pen: AnimalPen::House {},
        animal: Animal::Sheep,
        count: 1,
    }];
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    while !game.legal_actions().iter().any(|c| {
        matches!(
            c,
            Command::ChooseCard {
                card: CardId::HouseGoat,
                ..
            }
        )
    }) {
        apply(&mut game, Command::Advance);
    }
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::HouseGoat,
            cost: cards::CostChoice::Resources,
        },
    );
    for _ in 0..80 {
        if game.housing_observation().is_some() {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(game.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    let command = game.recommend().unwrap();
    assert!(
        matches!(&command, Command::ChooseHousing { plan, .. } if plan.released.get(&Good::Sheep)==Some(&1) && plan.placements.is_empty())
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("goat-pet-release", command.clone()).unwrap();
    assert_eq!(
        restored.apply("goat-pet-release", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game.apply("goat-pet-release", command).unwrap(), accepted);
    settle(&mut game);
    settle(&mut restored);
    assert_eq!(game, restored);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
    assert!(game.state.players[0].housing.is_empty());
}

#[test]
fn k_animal_habitats_goat_feeding_receipt_is_once_before_owner_payment() {
    let mut game = fixture(vec![CardId::HouseGoat], 4);
    activate(&mut game, CardId::HouseGoat);
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for p in &mut game.state.players {
        p.workers.fill(Some("forest".into()));
    }
    game.state.players[0].inventory.clear();
    for _ in 0..250 {
        if game.feeding_observation().is_some_and(|f| f.player == 0) {
            break;
        }
        let command = game
            .timing_observation()
            .map(|t| Command::ChooseEffect {
                player: t.player,
                key: t.choices[0].key,
            })
            .unwrap_or(Command::Advance);
        apply(&mut game, command);
    }
    assert_eq!(game.feeding_observation().unwrap().available_food, 1);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|e| {
            e.boundary.is_none() && matches!(&e.result, Some(rounds::LifecycleResult::AbilityReceipt { source, goods, .. })
            if source.card() == CardId::HouseGoat && goods == &crate::goods(&[(Good::Food, 1)]))
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].actor, Some(0));
    assert!(game.state.players[0].housing.is_empty());
}

#[test]
fn k_animal_habitats_forest_normal_birth_keeps_parent_and_child_on_card() {
    let mut game = fixture(
        vec![
            CardId::ForestPasture,
            CardId::Woodcutter,
            CardId::ClayMixer,
            CardId::WellBuilder,
        ],
        4,
    );
    for card in [
        CardId::Woodcutter,
        CardId::ClayMixer,
        CardId::WellBuilder,
        CardId::ForestPasture,
    ] {
        activate(&mut game, card);
    }
    game.state.players[0].inventory.insert(Good::Boar, 2);
    game.state.players[0].housing = vec![AnimalPlacement {
        pen: AnimalPen::Card {
            card: CardId::ForestPasture,
        },
        animal: Animal::Boar,
        count: 2,
    }];
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for p in &mut game.state.players {
        p.workers.fill(Some("forest".into()));
        p.inventory.insert(Good::Food, 4);
    }
    for _ in 0..350 {
        if game.breeding_observation().is_some_and(|b| b.player == 0) {
            break;
        }
        let command = if let Some(f) = game.feeding_observation() {
            Command::Feed {
                player: f.player,
                food: f.available_food.min(f.required),
            }
        } else {
            Command::Advance
        };
        apply(&mut game, command);
    }
    assert!(game.breeding_observation().is_some());
    let command = game.recommend().unwrap();
    assert!(
        matches!(&command, Command::ChooseBreeding { offspring, .. } if offspring.get(&Good::Boar)==Some(&1))
    );
    apply(&mut game, command);
    for _ in 0..80 {
        if game.state.players[0].inventory.get(&Good::Boar) == Some(&3)
            && !game.state.players[0].housing_pending
        {
            break;
        }
        let command = if game.housing_observation().is_some() {
            game.recommend().unwrap()
        } else {
            Command::Advance
        };
        apply(&mut game, command);
    }
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&3));
    assert!(game.state.players[0].housing.iter().any(|p| p.pen
        == AnimalPen::Card {
            card: CardId::ForestPasture
        }
        && p.count == 3));
    assert!(game.state.players[0].farm.pastures().is_empty());
}

#[test]
fn k_animal_habitats_layabout_skips_goat_food_for_its_owner_only() {
    let mut game = fixture(vec![CardId::HouseGoat, CardId::Layabout], 4);
    activate(&mut game, CardId::HouseGoat);
    activate(&mut game, CardId::Layabout);
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
        player.inventory.clear();
    }
    for _ in 0..250 {
        if let Some(feeding) = game.feeding_observation() {
            assert_eq!(feeding.player, 1);
            assert!(game.state.players[0].inventory.is_empty());
            assert!(!game.state.lifecycle_trace.iter().any(|event| matches!(
                &event.result,
                Some(rounds::LifecycleResult::AbilityReceipt { source, .. })
                    if source.card() == CardId::HouseGoat
            )));
            return;
        }
        let command = game
            .timing_observation()
            .map(|timing| Command::ChooseEffect {
                player: timing.player,
                key: timing.choices[0].key,
            })
            .unwrap_or(Command::Advance);
        apply(&mut game, command);
    }
    panic!("remaining players must still feed");
}

#[test]
fn k_animal_habitats_returning_goat_and_forest_restores_pet_and_rehouses_boars() {
    let mut game = fixture(
        vec![
            CardId::HouseGoat,
            CardId::ForestPasture,
            CardId::MadonnaStatue,
            CardId::Woodcutter,
            CardId::ClayMixer,
            CardId::WellBuilder,
        ],
        1,
    );
    for card in [
        CardId::Woodcutter,
        CardId::ClayMixer,
        CardId::WellBuilder,
        CardId::HouseGoat,
        CardId::ForestPasture,
    ] {
        activate(&mut game, card);
    }
    game.state.players[0].inventory.insert(Good::Boar, 2);
    game.state.players[0].housing = vec![AnimalPlacement {
        pen: AnimalPen::Card {
            card: CardId::ForestPasture,
        },
        animal: Animal::Boar,
        count: 2,
    }];
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    while !game.legal_actions().iter().any(|command| {
        matches!(
            command,
            Command::ChooseCard {
                card: CardId::MadonnaStatue,
                ..
            }
        )
    }) {
        apply(&mut game, Command::Advance);
    }
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::MadonnaStatue,
            cost: cards::CostChoice::ReturnImprovements {
                cards: vec![CardId::HouseGoat, CardId::ForestPasture],
            },
        },
    );
    for _ in 0..80 {
        if game.housing_observation().is_some() {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(game.housing_observation().is_some());
    assert!(
        game.state
            .card_table
            .activation(CardId::HouseGoat)
            .is_none()
    );
    assert!(
        game.state
            .card_table
            .activation(CardId::ForestPasture)
            .is_none()
    );
    let command = game.recommend().unwrap();
    assert!(matches!(&command, Command::ChooseHousing { plan, .. }
    if plan.released == goods(&[(Good::Boar, 1)])
        && plan.placements == vec![AnimalPlacement {
            pen: AnimalPen::House {}, animal: Animal::Boar, count: 1,
        }]));
    apply(&mut game, command);
    settle(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::MadonnaStatue)
    );
}
