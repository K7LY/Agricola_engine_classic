use super::*;
use crate::card_table::CardTable;
use crate::farm::{CellId, Crop, FarmPlan, Planting};
use crate::rounds::LifecycleEffect;

fn cell(value: u8) -> CellId {
    CellId::try_from(value).unwrap()
}

fn planting(value: u8, crop: Crop) -> Planting {
    Planting {
        site: cell(value).into(),
        crop,
    }
}

fn paired_plan() -> FarmPlan {
    FarmPlan::SowWithScarecrow {
        plantings: vec![planting(2, Crop::Grain)],
        cell: cell(2),
        smallholder: false,
    }
}

fn fixture(active: &[CardId], hand: &[CardId], field_cells: &[u8]) -> Game {
    let mut game = Game::new(116_324, 0).unwrap();
    let mut cards = active.to_vec();
    cards.extend_from_slice(hand);
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == 0 { cards.clone() } else { vec![] }
    }))
    .unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: field_cells.iter().map(|&value| cell(value)).collect(),
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[
        (Good::Food, 100),
        (Good::Wood, 100),
        (Good::Clay, 100),
        (Good::Reed, 100),
    ]);
    for &card in active {
        let conditions = game.card_play_conditions(0, Some(0));
        let cost = if card == CardId::CornStorehouse {
            CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Wood, 2), (Good::Reed, 2)]),
            }
        } else {
            CostChoice::Resources
        };
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                cost,
                conditions,
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(
                prepared,
                activation,
                conditions.farm,
                cards::CardPlayTiming::Ordinary,
            )
            .unwrap();
    }
    game
}

fn apply(game: &mut Game, command: Command) {
    let id = format!("scarecrow-interaction-{}", game.ledger.len());
    game.apply(&id, command).unwrap();
}

fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..100 {
        if condition(game) {
            return;
        }
        apply(game, Command::Advance);
    }
    panic!("Scarecrow interaction did not reach its expected boundary");
}

fn choose_farm(plan: FarmPlan) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 0,
        plan,
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        decline_hedge_keeper: false,
    }
}

#[test]
fn z_scarecrow_interaction_existing_pair_disables_smallholder_on_another_field() {
    let mut game = fixture(&[CardId::Scarecrow, CardId::Smallholder], &[], &[2, 3]);
    let (paired, _, _) = game
        .plan_farm_crop_body(0, &game.state.players[0].farm, &paired_plan(), None)
        .unwrap();
    game.state.players[0].farm = paired;
    game.state.players[0].inventory = goods(&[(Good::Grain, 1)]);
    let ordinary = FarmPlan::Sow {
        plantings: vec![planting(3, Crop::Grain)],
    };
    let smallholder = FarmPlan::SowWithSmallholder {
        plantings: vec![planting(3, Crop::Grain)],
    };
    let plans = game.legal_sow_plans(0, &game.state.players[0].inventory, None);
    assert!(plans.contains(&ordinary));
    assert!(!plans.iter().any(FarmPlan::smallholder));
    assert!(
        game.plan_farm_crop_body(0, &game.state.players[0].farm, &smallholder, None)
            .is_err()
    );
    assert_eq!(game.state.players[0].farm.fields().len(), 2);
    assert_eq!(game.state.players[0].farm.crop_field_equivalent_count(), 3);
}

#[test]
fn z_scarecrow_interaction_prerequisites_count_stacks_and_effects_keep_physical_fields() {
    let mut game = fixture(
        &[CardId::Scarecrow],
        &[CardId::StrawThatchedRoof, CardId::AnimalFeed],
        &[2, 3, 4],
    );
    let plan = FarmPlan::SowWithScarecrow {
        plantings: vec![
            planting(2, Crop::Grain),
            planting(3, Crop::Grain),
            planting(4, Crop::Vegetable),
        ],
        cell: cell(2),
        smallholder: false,
    };
    let (planted, _, _) = game
        .plan_farm_crop_body(0, &game.state.players[0].farm, &plan, None)
        .unwrap();
    game.state.players[0].farm = planted;
    let facts = game.card_farm_facts(0);
    assert_eq!(facts.fields, 3);
    assert_eq!(facts.planted_fields, 3);
    assert_eq!(facts.grain_fields, 2);
    assert_eq!(facts.grain_plantings, 3);
    assert_eq!(facts.additional_crop_fields, 1);
    let can_play = |game: &Game, card| {
        game.state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                1,
            )
            .is_ok()
    };
    assert!(can_play(&game, CardId::StrawThatchedRoof));
    assert!(can_play(&game, CardId::AnimalFeed));
    let depleted = game.state.players[0].farm.field_stacks(cell(2))[0].clone();
    for _ in 0..depleted.count {
        game.state.players[0]
            .farm
            .harvest_stack(depleted.id)
            .unwrap();
    }
    assert!(!can_play(&game, CardId::StrawThatchedRoof));
    assert!(!can_play(&game, CardId::AnimalFeed));
    let after = game.card_farm_facts(0);
    assert_eq!(after.fields, facts.fields);
    assert_eq!(after.planted_fields, facts.planted_fields);
    assert_eq!(after.grain_fields, facts.grain_fields);
    assert_eq!(after.additional_crop_fields, 0);
}

#[test]
fn z_scarecrow_interaction_corn_storehouse_pays_two_seeds_and_reduces_both_stacks() {
    let mut game = fixture(&[CardId::Scarecrow, CardId::CornStorehouse], &[], &[2, 3]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Grain, 2)]);
    game.state.round = 4;
    game.state.phase = Phase::Harvest;
    game.state.lifecycle.clear();
    let operation = game.operation("harvest-field", None).unwrap();
    game.state.lifecycle.push_back(LifecycleStep::new(
        Phase::Harvest,
        4,
        &operation,
        Some(Boundary::End),
        Some(0),
        LifecycleEffect::None,
    ));
    apply(&mut game, Command::Advance);
    let choice = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::CornStorehouse)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    assert!(game.legal_actions().contains(&choose_farm(paired_plan())));
    apply(&mut game, choose_farm(paired_plan()));
    until(&mut game, |game| {
        game.state.players[0].farm.field_stacks(cell(2)).len() == 2
    });
    let actor = &game.state.players[0];
    assert!(!actor.inventory.contains_key(&Good::Wood));
    assert!(!actor.inventory.contains_key(&Good::Grain));
    assert_eq!(
        actor
            .farm
            .field_stacks(cell(2))
            .iter()
            .map(|stack| stack.count)
            .collect::<Vec<_>>(),
        vec![2, 2]
    );
}

#[test]
fn z_scarecrow_interaction_single_seed_grants_exclude_the_extra_seed() {
    let mut game = fixture(&[CardId::Scarecrow], &[], &[2, 3]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Grain, 2)]);
    let limited = cards::GrantedAction::Sow {
        maximum_plantings: Some(1),
        crop: None,
    };
    let unlimited = cards::GrantedAction::Sow {
        maximum_plantings: None,
        crop: None,
    };
    let limited_choices = game.granted_farm_choices(0, &limited);
    assert!(!limited_choices.is_empty());
    assert!(
        limited_choices
            .iter()
            .all(|choice| choice.plan.scarecrow_cell().is_none())
    );
    assert!(
        game.granted_farm_choices(0, &unlimited)
            .iter()
            .any(|choice| choice.plan == paired_plan())
    );
}
