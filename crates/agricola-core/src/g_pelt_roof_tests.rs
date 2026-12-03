use super::*;

use farm::{CellId, FarmPlan, HouseMaterial, RenovationRoute};
use std::num::NonZeroU32;
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("pelt-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..250 {
        if ready(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing.choices.iter().find(|choice| choice.execution == abilities::Execution::Mandatory).map_or(
                Command::FinishTiming { player:timing.player },
                |choice| game.legal_actions().into_iter().find(|command| matches!(command,
                    Command::ChooseEffect { key,.. } | Command::ChooseEffectOption { key,.. } if *key == choice.key)).expect("executable mandatory effect"))
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded Pelt Roof resolution");
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}
fn fixture(extra: &[CardId]) -> Game {
    let mut hand = vec![CardId::Woodcutter, CardId::ClayWorker, CardId::PeltRoof];
    hand.extend_from_slice(extra);
    let mut game = Game::new(419, 0).unwrap();
    game.state.card_table = CardTable::new([hand.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    game.state.players[0].inventory = goods(&[
        (Good::Food, 20),
        (Good::Wood, 20),
        (Good::Clay, 20),
        (Good::Stone, 20),
        (Good::Reed, 20),
    ]);
    hand.push(CardId::Fireplace2);
    for card in hand.into_iter().filter(|card| {
        !matches!(
            *card,
            CardId::MadonnaStatue
                | CardId::WoodenHutExtension
                | CardId::ClayHutExtension
                | CardId::StoneHouseExtension
        )
    }) {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, Some(0)),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game
}
fn stored(game: &Game) -> u32 {
    game.pelt_roof_reed(0).unwrap().1
}
fn cook(game: &mut Game, animal: Good, units: u32) {
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&animal))
        .unwrap();
    apply(
        game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index,
            units,
        },
    );
}
fn take_reed(game: &mut Game, amount: Option<u32>) {
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::PeltRoof)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::PeltRoof)
        .unwrap()
        .key;
    let command = amount.map_or(Command::ChooseEffect { player: 0, key }, |amount| {
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::StoreSupplyGood {
                amount: NonZeroU32::new(amount).unwrap(),
            },
        }
    });
    apply(game, command);
    until(game, |game| game.state.lifecycle.is_empty());
}
fn deposit(game: &mut Game, amount: u32) {
    game.state.players[0].inventory.insert(Good::Boar, amount);
    cook(game, Good::Boar, amount);
    take_reed(game, None);
}
fn house_plan(amount: u32, clay: u32, wood: u32) -> cards::HouseCostPlan {
    cards::HouseCostPlan {
        miser: false,
        cat_lover: None,
        spars: None,
        construction_discount: None,
        contractor_resource: None,
        expert_builder: Default::default(),
        reed: cards::ReedCostPlan::PeltRoof {
            clay,
            wood,
            amount: NonZeroU32::new(amount).unwrap(),
        },
        frame: None,
        designer: None,
    }
}
fn room(amount: u32) -> cards::RoomCostChoice {
    cards::RoomCostChoice::Modified {
        base_card: None,
        substitutions: house_plan(amount, 0, 0),
    }
}
fn build(count: usize, amount: u32) -> Command {
    Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Build {
            rooms: (2..2 + count)
                .map(|x| CellId::new(x as u8, 0).unwrap())
                .collect(),
            stables: vec![],
        },
        room_costs: vec![room(amount); count],
        renovation_cost: None,
        wood_substitution: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    }
}
fn start_build(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
}

#[test]
fn g_pelt_roof_actual_operation_uses_pairs_and_optional_partial_supply_stock() {
    let mut game = fixture(&[]);
    let personal_reed = game.state.players[0].inventory[&Good::Reed];

    for _ in 0..2 {
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        cook(&mut game, Good::Sheep, 1);
        until(&mut game, settled);
        assert_eq!(stored(&game), 0);
    }
    game.state.players[0].inventory.insert(Good::Sheep, 2);
    cook(&mut game, Good::Sheep, 2);
    take_reed(&mut game, None);
    assert_eq!(stored(&game), 1);
    game.state.players[0].inventory.insert(Good::Cattle, 3);
    cook(&mut game, Good::Cattle, 3);
    take_reed(&mut game, Some(1));
    assert_eq!(stored(&game), 2);
    deposit(&mut game, 2);
    assert_eq!(stored(&game), 4);
    assert_eq!(game.state.players[0].inventory[&Good::Reed], personal_reed);
    assert!(game.state.lifecycle_trace.iter().any(|event| event.operation.target == "supply-goods-store" && event.boundary.is_none()));
}

#[test]
fn g_pelt_roof_designer_compaction_keeps_payable_two_room_candidate() {
    let mut game = fixture(&[CardId::AlternativeDesigner]);
    deposit(&mut game, 4);
    game.state.players[0].inventory = goods(&[(Good::Wood, 10)]);
    start_build(&mut game);

    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Build { rooms, stables },
                    room_costs,
                    ..
                } if rooms.len() == 2
                    && stables.is_empty()
                    && room_costs.iter().map(|cost| cost.stored_reed()).sum::<u32>() == 4
            )
        })
        .expect("a two-room candidate must retain the payable card Reed source");
    apply(&mut game, command);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert_eq!(stored(&game), 0);
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn g_pelt_roof_actual_two_rooms_pay_same_physical_stock_save_retry_and_undo() {
    let mut game = fixture(&[]);
    deposit(&mut game, 4);
    game.state.players[0].inventory = goods(&[(Good::Wood, 10)]);
    let before = game.state.clone();
    start_build(&mut game);
    let command = build(2, 2);
    assert!(game.legal_actions().contains(&command));
    assert_eq!(
        game.record_decision(&command)
            .unwrap()
            .unwrap()
            .resolve(&game)
            .unwrap(),
        command
    );
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::PaymentBody)
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("pelt-room-payment", Command::Advance).unwrap();
    assert_eq!(
        game.apply("pelt-room-payment", Command::Advance).unwrap(),
        receipt
    );
    restored
        .apply("pelt-room-payment", Command::Advance)
        .unwrap();
    assert_eq!(game, restored);
    assert_eq!(stored(&game), 2);
    until(&mut game, settled);
    until(&mut restored, settled);
    assert_eq!(game, restored);
    assert_eq!(stored(&game), 0);
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert!(game.state.players[0].inventory.is_empty());
    let payments = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::PaymentBody)
        .map(|entry| entry.farm.as_ref().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(payments.len(), 2);
    for fact in payments {
        assert_eq!(fact.cost, goods(&[(Good::Wood, 5), (Good::Reed, 2)]));
        assert_eq!(fact.stored_reed.unwrap().amount.get(), 2);
    }
    let aggregate = game
        .state
        .trace
        .iter()
        .find(|entry| {
            entry
                .operation
                .as_ref()
                .is_some_and(|operation| operation.target == "house-extend")
                && entry.boundary == Some(Boundary::After)
        })
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert_eq!(aggregate.cost, goods(&[(Good::Wood, 10), (Good::Reed, 4)]));
    assert_eq!(aggregate.stored_reed.unwrap().amount.get(), 4);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_pelt_roof_room_selection_checks_the_combined_balance_atomically() {
    let mut game = fixture(&[]);
    deposit(&mut game, 3);
    game.state.players[0].inventory = goods(&[(Good::Wood, 10)]);
    start_build(&mut game);
    let command = build(2, 2);
    assert!(!game.legal_actions().contains(&command));
    let before = game.clone();
    assert!(game.apply("pelt-overdraw", command).is_err());
    assert_eq!(game, before);
    assert_eq!(stored(&game), 3);
}

#[test]
fn g_pelt_roof_flat_roof_plan_pays_remaining_reed_after_clay_or_wood() {
    for (roof, clay, wood, stock, cost) in [
        (
            CardId::ClayRoof,
            1,
            0,
            goods(&[(Good::Wood, 5), (Good::Clay, 1)]),
            goods(&[(Good::Wood, 5), (Good::Clay, 1), (Good::Reed, 1)]),
        ),
        (
            CardId::BrushwoodRoof,
            0,
            1,
            goods(&[(Good::Wood, 6)]),
            goods(&[(Good::Wood, 6), (Good::Reed, 1)]),
        ),
    ] {
        let mut game = fixture(&[roof]);
        deposit(&mut game, 1);
        game.state.players[0].inventory = stock;
        start_build(&mut game);
        let mut command = build(1, 1);
        if let Command::ChooseFarm { room_costs, .. } = &mut command {
            room_costs[0] = cards::RoomCostChoice::Modified {
                base_card: None,
                substitutions: house_plan(1, clay, wood),
            };
        }
        assert!(game.legal_actions().contains(&command));
        apply(&mut game, command);
        until(&mut game, settled);
        assert_eq!(stored(&game), 0);
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(
            game.state
                .trace
                .iter()
                .find(|entry| entry.stage == Stage::PaymentBody)
                .unwrap()
                .farm
                .as_ref()
                .unwrap()
                .cost,
            cost
        );
    }
}

#[test]
fn g_pelt_roof_actual_renovation_debits_card_reed_and_records_full_cost() {
    let mut game = fixture(&[]);
    deposit(&mut game, 1);
    game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
    game.state.round = game
        .scheduled_space_round("renovate_then_improvement")
        .unwrap();
    game.state
        .spaces
        .push(round_space("renovate_then_improvement"));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "renovate_then_improvement".into(),
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let command = Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Renovate {
            route: RenovationRoute::NextMaterial,
        },
        room_costs: vec![],
        renovation_cost: Some(house_plan(1, 0, 0)),
        wood_substitution: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, settled);
    assert_eq!(stored(&game), 0);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(
        game.state
            .trace
            .iter()
            .find(|entry| entry.stage == Stage::PaymentBody)
            .unwrap()
            .farm
            .as_ref()
            .unwrap()
            .cost,
        goods(&[(Good::Clay, 2), (Good::Reed, 1)])
    );
}

#[test]
fn g_pelt_roof_raw_cooking_input_remains_available_to_tanner() {
    let mut game = fixture(&[CardId::Tanner]);
    game.state.players[0].inventory.insert(Good::Boar, 2);
    cook(&mut game, Good::Boar, 2);
    take_reed(&mut game, None);
    assert_eq!(stored(&game), 2);
    let tanner_source = game
        .state
        .card_table
        .rule_source(0, CardId::Tanner)
        .unwrap();
    assert!(game.state.card_animal_states.iter().any(|state| state.source == tanner_source && matches!(&state.holding,card_animals::CardAnimalHolding::StoredConverted { animals } if animals.get(&Good::Boar) == Some(&2))));
}

#[test]
fn g_pelt_roof_stored_reed_is_not_an_improvement_or_hut_extension_payment() {
    for (card, material, good, amount) in [
        (
            CardId::WoodenHutExtension,
            HouseMaterial::Wood,
            Good::Wood,
            5,
        ),
        (CardId::ClayHutExtension, HouseMaterial::Clay, Good::Clay, 4),
        (
            CardId::StoneHouseExtension,
            HouseMaterial::Stone,
            Good::Stone,
            3,
        ),
    ] {
        let mut game = fixture(&[card]);
        deposit(&mut game, 2);
        while game.state.players[0].farm.material() != material {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
        }
        game.state.players[0].inventory = goods(&[(good, amount)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        let command = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        assert!(!game.legal_actions().contains(&command));
        let personal = game.state.players[0].inventory.clone();
        let before = game.clone();
        assert!(
            game.apply("pelt-unaffordable-improvement", command.clone())
                .is_err()
        );
        assert_eq!(game, before);
        assert_eq!(
            game.state.pending.as_ref().unwrap().stage,
            Stage::ActionChoice
        );
        assert_eq!(game.state.players[0].inventory, personal);
        assert!(!game.state.card_table.owned(0).unwrap().contains(&card));
        assert_eq!(stored(&game), 2);
        game.state.players[0].inventory.insert(Good::Reed, 1);
        assert!(game.legal_actions().contains(&command));
        apply(&mut game, command);
        until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardBody)
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Reed), None);
        assert_eq!(stored(&game), 2);
    }
}

fn return_roof(game: &mut Game) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::MadonnaStatue,
            &Inventory::new(),
            CostChoice::ReturnImprovements {
                cards: vec![CardId::PeltRoof, CardId::Fireplace2],
            },
            game.card_play_conditions(0, None),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}
#[test]
fn g_pelt_roof_payment_and_farm_body_reject_a_returned_physical_source() {
    for after_payment in [false, true] {
        let mut game = fixture(&[CardId::MadonnaStatue]);
        deposit(&mut game, 2);
        game.state.players[0].inventory = goods(&[(Good::Wood, 5)]);
        start_build(&mut game);
        apply(&mut game, build(1, 2));
        until(&mut game, |game| {
            game.state.pending.as_ref().is_some_and(|pending| {
                pending.stage
                    == if after_payment {
                        Stage::FarmBody
                    } else {
                        Stage::PaymentBody
                    }
            })
        });
        return_roof(&mut game);
        let before = game.clone();
        assert!(game.apply("pelt-source-lost", Command::Advance).is_err());
        assert_eq!(game, before);
        assert_eq!(game.state.players[0].farm.room_count(), 2);
    }
}
#[test]
fn g_pelt_roof_plan_deserialization_requires_positive_card_amount() {
    let plan = house_plan(2, 0, 0);
    let value = serde_json::to_value(plan).unwrap();
    assert_eq!(
        serde_json::from_value::<cards::HouseCostPlan>(value.clone()).unwrap(),
        plan
    );
    let mut zero = value;
    zero["reed"]["amount"] = serde_json::json!(0);
    assert!(serde_json::from_value::<cards::HouseCostPlan>(zero).is_err());
    assert!(cards::quote_room_cost(HouseMaterial::Wood, room(2), &[]).is_err());
    assert!(cards::quote_room_cost(HouseMaterial::Wood, room(3), &[CardId::PeltRoof]).is_err());
}

#[test]
fn g_pelt_roof_stone_crane_uses_stored_reed_for_an_actual_copied_room() {
    let mut game = fixture(&[CardId::StoneCrane]);
    deposit(&mut game, 2);
    game.state.players[0].inventory = goods(&[(Good::Wood, 4)]);
    game.state.players[1].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2)]);
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 1 && pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            player: 1,
            plan: FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
    until(&mut game, |game| {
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
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::StoneCrane)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 0 && pending.stage == Stage::ActionChoice)
    });
    let mut command = build(1, 2);
    if let Command::ChooseFarm { room_costs, .. } = &mut command {
        let mut substitutions = house_plan(2, 0, 0);
        substitutions.construction_discount = Some(Good::Wood);
        room_costs[0] = cards::RoomCostChoice::Modified {
            base_card: None,
            substitutions,
        };
    }
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[1].farm.room_count(), 3);
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(stored(&game), 0);
    assert_eq!(game.state.current_player, Some(2));
    assert!(game.state.trace.iter().any(|entry| entry.actor == 0
        && entry.stage == Stage::PaymentBody
        && entry.farm.as_ref().is_some_and(|fact| {
            fact.cost == goods(&[(Good::Wood, 4), (Good::Reed, 2)])
                && fact
                    .stored_reed
                    .is_some_and(|payment| payment.amount.get() == 2)
        })));
}

#[test]
fn g_pelt_roof_stone_crane_designer_compaction_retains_card_reed_candidate() {
    let mut game = fixture(&[CardId::StoneCrane, CardId::AlternativeDesigner]);
    deposit(&mut game, 4);
    let original_stock = goods(&[(Good::Wood, 8), (Good::Clay, 2), (Good::Stone, 2)]);
    game.state.players[0].inventory = original_stock.clone();
    game.state.players[1].inventory = goods(&[(Good::Wood, 10), (Good::Reed, 4)]);
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 1 && pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            player: 1,
            plan: FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap(), CellId::new(3, 0).unwrap()],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary; 2],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
    until(&mut game, |game| {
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
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::StoneCrane)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 0 && pending.stage == Stage::ActionChoice)
    });
    assert!(game.farm_payment_domain(0).unwrap().truncated);
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseFarm {
            player: 0, plan: FarmPlan::Build { rooms, stables }, room_costs, ..
        } if rooms.len() == 2 && stables.is_empty()
            && room_costs.iter().map(|cost| cost.stored_reed()).sum::<u32>() > 0)
        })
        .expect("compacted copied-extension choices retain a payable card Reed candidate");
    let used_reed = match &command {
        Command::ChooseFarm { room_costs, .. } => room_costs
            .iter()
            .map(|cost| cost.stored_reed())
            .sum::<u32>(),
        _ => unreachable!(),
    };
    let mut direct = game.clone();
    let mut direct_command = command.clone();
    if let Command::ChooseFarm { room_costs, .. } = &mut direct_command {
        let mut substitutions = house_plan(2, 0, 0);
        substitutions.construction_discount = Some(Good::Wood);
        *room_costs = vec![
            cards::RoomCostChoice::Modified {
                base_card: None,
                substitutions,
            };
            2
        ];
    }
    assert!(!game.legal_actions().contains(&direct_command));
    apply(&mut direct, direct_command);
    until(&mut direct, settled);
    assert_eq!(direct.state.players[0].farm.room_count(), 4);
    assert_eq!(stored(&direct), 0);
    assert_eq!(
        direct.state.players[0].inventory,
        goods(&[(Good::Clay, 2), (Good::Stone, 2)])
    );

    apply(&mut game, command);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert_eq!(game.state.players[1].farm.room_count(), 4);
    assert_eq!(stored(&game), 4 - used_reed);
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), None);
    for good in [Good::Wood, Good::Clay, Good::Stone] {
        let paid: u32 = game
            .state
            .trace
            .iter()
            .filter(|entry| entry.actor == 0 && entry.stage == Stage::PaymentBody)
            .filter_map(|entry| entry.farm.as_ref())
            .map(|fact| fact.cost.get(&good).copied().unwrap_or(0))
            .sum();
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0),
            original_stock.get(&good).copied().unwrap_or(0) - paid
        );
    }
    assert_eq!(game.state.current_player, Some(2));
}
