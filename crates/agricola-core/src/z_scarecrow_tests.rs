use super::*;
#[test]
fn z_scarecrow_requires_two_empty_crop_fields_and_has_no_printed_cost() {
    let card = CardId::try_from(103324).unwrap();
    let definition = cards::card(card).unwrap();
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(definition.printed_points, 0);
    assert!(definition.conversions.is_empty());
}

use crate::farm::{CellId, Crop, Farm, FarmPlan, Planting};
fn field(cell: u8) -> CellId {
    CellId::try_from(cell).unwrap()
}
fn planted_plan(cell: CellId, smallholder: bool) -> FarmPlan {
    FarmPlan::SowWithScarecrow {
        plantings: vec![Planting {
            site: cell.into(),
            crop: Crop::Grain,
        }],
        cell,
        smallholder,
    }
}
fn game_with_cards(cards: &[CardId]) -> Game {
    let mut game = Game::new(317, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == 0 { cards.to_vec() } else { vec![] }
    }))
    .unwrap();
    let farm = cards::FarmFacts {
        empty_crop_fields: 2,
        total_animals: 4,
        ..Default::default()
    };
    for &card in cards {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &goods(&[(Good::Wood, 100), (Good::Food, 100)]),
                CostChoice::Resources,
                crate::card_table::CardPlayConditions {
                    occupation_food_cost: Some(0),
                    owner_on_fishing: false,
                    farm,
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
    game
}
#[test]
fn z_scarecrow_two_independent_stacks_share_only_physical_geometry() {
    let cell = field(2);
    let farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap()
        .0;
    let (mut planted, cost) = farm.plan(planted_plan(cell, false)).unwrap();
    assert_eq!(cost, goods(&[(Good::Grain, 2), (Good::Wood, 1)]));
    assert_eq!(planted.fields().len(), 1);
    assert_eq!(planted.field_stacks(cell).len(), 2);
    assert_ne!(
        planted.field_stacks(cell)[0].id,
        planted.field_stacks(cell)[1].id
    );
    assert_eq!(planted.planted_field_count(Crop::Grain), 1);
    assert_eq!(planted.planted_crop_stack_count(Crop::Grain), 2);
    assert_eq!(planted.harvest_fields(), goods(&[(Good::Grain, 2)]));
    let first = planted.field_stacks(cell)[0].id;
    let second = planted.field_stacks(cell)[1].id;
    planted.harvest_stack(first).unwrap();
    planted.harvest_stack(first).unwrap();
    assert_eq!(planted.field_stacks(cell)[0].id, second);
    assert_eq!(planted.harvest_fields(), goods(&[(Good::Grain, 1)]));
    assert_eq!(planted.fields().len(), 1);
    assert!(
        farm.plan(FarmPlan::SowWithScarecrow {
            cell,
            smallholder: false,
            plantings: vec![Planting {
                site: cell.into(),
                crop: Crop::Vegetable
            }]
        })
        .is_err()
    );
    let (planted, _) = farm.plan(planted_plan(cell, false)).unwrap();
    assert!(planted.plan(planted_plan(cell, false)).is_err());
    let json = serde_json::to_value(&planted).unwrap();
    let mut bad = json.clone();
    bad["cells"][2]["stacks"][1]["crop"] = serde_json::json!("vegetable");
    assert!(serde_json::from_value::<Farm>(bad).is_err());
    let mut old = json;
    old["cells"][2]
        .as_object_mut()
        .unwrap()
        .insert("stack".into(), serde_json::Value::Null);
    assert!(serde_json::from_value::<Farm>(old).is_err());
}
#[test]
fn z_scarecrow_composes_each_stack_bonus_and_empty_card_field_prerequisite() {
    let game = game_with_cards(&[
        CardId::Fieldsman,
        CardId::Smallholder,
        CardId::Scarecrow,
        CardId::PlanterBox,
        CardId::LiquidManure,
    ]);
    let cell = field(2);
    let farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap()
        .0;
    let plan = planted_plan(cell, true);
    let (body, cost, sow) = game.plan_farm_crop_body(0, &farm, &plan, None).unwrap();
    assert_eq!(cost, goods(&[(Good::Grain, 2), (Good::Wood, 1)]));
    assert_eq!(
        body.field_stacks(cell)
            .iter()
            .map(|stack| stack.count)
            .collect::<Vec<_>>(),
        vec![7, 7]
    );
    assert_eq!(sow.unwrap().result.stacks.len(), 2);
    let (forecast, _, _) = game.plan_farm_with_crops(0, &farm, &plan, None).unwrap();
    assert_eq!(
        forecast
            .field_stacks(cell)
            .iter()
            .map(|stack| stack.count)
            .collect::<Vec<_>>(),
        vec![8, 8]
    );
    assert_eq!(game.sow_sources(0, &plan).len(), 2);
    assert!(game.plan_farm_crop_body(1, &farm, &plan, None).is_err());
    let (two_fields, _) = farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![field(3)],
        })
        .unwrap();
    assert!(
        game.plan_farm_crop_body(0, &two_fields, &plan, None)
            .is_err()
    );
    let mut crop_game = game_with_cards(&[
        CardId::Fieldsman,
        CardId::Smallholder,
        CardId::Forester,
        CardId::Beanfield,
        CardId::LettucePatch,
        CardId::Copse,
        CardId::Scarecrow,
    ]);
    crop_game.state.players[0].farm = farm.clone();
    assert_eq!(crop_game.empty_crop_field_count(0), 3);
    let card_planting = Planting {
        site: SowSite::Card {
            card: CardId::Beanfield,
            slot: 0,
        },
        crop: Crop::Vegetable,
    };
    assert!(
        crop_game
            .plan_farm_crop_body(
                0,
                &farm,
                &FarmPlan::Sow {
                    plantings: vec![card_planting.clone()],
                },
                None
            )
            .is_ok()
    );
    let card_only = FarmPlan::SowWithScarecrow {
        cell,
        smallholder: false,
        plantings: vec![card_planting],
    };
    assert!(matches!(
        crop_game.plan_farm_crop_body(0, &farm, &card_only, None),
        Err(RuleError::InvalidFarmPlan(message))
            if message == "Scarecrow requires a newly sown physical grain field"
    ));
    let source = crop_game
        .state
        .card_table
        .rule_source(0, CardId::Beanfield)
        .unwrap();
    crop_game.state.players[0]
        .card_crops
        .sow(source, 0, Crop::Vegetable, 0)
        .unwrap();
    assert_eq!(crop_game.empty_crop_field_count(0), 2);
    assert_eq!(
        cards::card(CardId::Scarecrow).unwrap().prerequisite,
        cards::Prerequisite::EmptyCropFields { minimum: 2 }
    );
}
