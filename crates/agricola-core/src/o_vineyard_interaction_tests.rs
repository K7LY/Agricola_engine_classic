use super::*;
use crate::farm::{CellId, Crop, FarmPlan, Planting};

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("vineyard-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn next_command(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map(|choice| Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    if let Some(housing) = game.housing_observation() {
        return Command::ChooseHousing {
            player: housing.player,
            plan: housing.recommended,
        };
    }
    if settled(game) && game.state.phase == Phase::Work {
        let actions = game.legal_actions();
        for space in [
            "p5_wood_4",
            "p5_clay_3",
            "reed_bank",
            "clay_pit",
            "fishing",
            "day_laborer",
            "grain_seeds",
            "p5_reed_stone_wood",
            "p5_build_room_or_traveling_players",
            "forest",
            "starting_player",
        ] {
            if let Some(command) = actions
                .iter()
                .find(|command| matches!(command, Command::Place { space: id, .. } if id == space))
            {
                return command.clone();
            }
        }
    }
    game.recommend().unwrap_or(Command::Advance)
}

#[track_caller]
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..2500 {
        if ready(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!(
        "Vineyard interaction did not reach its boundary: round {}, phase {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn fixture(owned: &[CardId], hand: &[CardId]) -> Game {
    let mut game = Game::new(105_021, 0).unwrap();
    game.state.card_table = CardTable::new([
        owned.iter().chain(hand).copied().collect(),
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for actor in &mut game.state.players {
        actor.inventory = goods(&[(Good::Food, 40)]);
    }
    game.state.players[0].inventory = goods(&[
        (Good::Food, 40),
        (Good::Wood, 40),
        (Good::Clay, 40),
        (Good::Stone, 40),
        (Good::Grain, 1),
        (Good::Sheep, 4),
    ]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![CellId::new(4, 1).unwrap(), CellId::new(4, 2).unwrap()],
        })
        .unwrap()
        .0;
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Fence {
            edges: CellId::new(4, 1).unwrap().edges().to_vec(),
        })
        .unwrap()
        .0;
    game.state.players[0].housing = livestock::recommend_housing(
        &game.effective_animal_capacities(0),
        &game.state.players[0].inventory,
    )
    .unwrap()
    .placements;
    for &card in owned {
        let facts = game.card_farm_facts(0);
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                card_table::CardPlayConditions {
                    occupation_food_cost: (cards::metadata(card).kind
                        == cards::CardKind::Occupation)
                        .then_some(0),
                    farm: facts,
                    owner_on_fishing: false,
                },
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(prepared, activation, facts, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    schedule_round_space_for_test(&mut game, "sow_and_bake");
    if !game
        .state
        .spaces
        .iter()
        .any(|space| space.id == "sow_and_bake")
    {
        game.state.spaces.push(round_space("sow_and_bake"));
    }
    game
}

fn food(slot: u8) -> Planting {
    Planting {
        site: SowSite::Card {
            card: CardId::Vineyard,
            slot,
        },
        crop: Crop::Food,
    }
}

fn choose_farm(plan: FarmPlan) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 0,
        plan,
        decline_hedge_keeper: false,
        wood_carver: None,
        renovation_cost: None,
        room_costs: vec![],
    }
}

fn start(game: &mut Game, space: &str) {
    let command = game
        .legal_actions()
        .into_iter()
        .find(
            |command| matches!(command, Command::Place { player: 0, space: id, .. } if id == space),
        )
        .unwrap();
    apply(game, command);
}

fn sow(game: &mut Game, plantings: Vec<Planting>) {
    let choice = choose_farm(FarmPlan::Sow { plantings });
    start(game, "sow_and_bake");
    until(game, |game| game.legal_actions().contains(&choice));
    apply(game, choice);
    until(game, settled);
}

#[test]
fn o_vineyard_interaction_mixed_fieldsman_after_preserves_food_and_field_boundaries() {
    for food_slots in 1..=2 {
        let mut game = fixture(
            &[
                CardId::Fieldsman,
                CardId::Smallholder,
                CardId::LiquidManure,
                CardId::PlanterBox,
                CardId::Vineyard,
            ],
            &[],
        );
        let cell = CellId::try_from(2).unwrap();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0;
        let checkpoint = game.state.clone();
        let personal = game.state.players[0].inventory.clone();
        let mut plantings: Vec<_> = (0..food_slots).map(food).collect();
        plantings.push(Planting {
            site: cell.into(),
            crop: Crop::Grain,
        });
        plantings.sort_by_key(|planting| (planting.site, planting.crop));
        let choice = choose_farm(FarmPlan::SowWithSmallholder { plantings });
        start(&mut game, "sow_and_bake");
        until(&mut game, |game| game.legal_actions().contains(&choice));
        apply(&mut game, choice);
        until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FarmAfter)
        });
        assert_eq!(
            game.state.players[0].card_crops.goods(),
            goods(&[(Good::Food, 4 * u32::from(food_slots))])
        );
        assert_eq!(
            game.state.players[0].farm.crops(),
            goods(&[(Good::Grain, 7)])
        );
        let body = game.state.trace.last().unwrap().clone();
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let bonus = if food_slots == 1 { 1 } else { 0 };
        if bonus == 1 {
            until(&mut game, |game| {
                game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::Fieldsman)
                })
            });
            until(&mut restored, |game| {
                game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::Fieldsman)
                })
            });
            let timing = game.timing_observation().unwrap();
            assert_eq!(timing.operation.target, "crop-sow");
            assert_eq!(timing.boundary, Boundary::After);
            let effect = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::Fieldsman)
                .unwrap();
            assert_eq!(effect.execution, abilities::Execution::Mandatory);
            assert!(
                matches!(&effect.effect, TimingEffect::PlaceCrops { stacks, amount: 1 } if stacks.len() == 2)
            );
            let command = Command::ChooseEffect {
                player: 0,
                key: effect.key,
            };
            let accepted = game
                .apply("vineyard-mixed-fieldsman", command.clone())
                .unwrap();
            restored
                .apply("vineyard-mixed-fieldsman", command.clone())
                .unwrap();
            let once = game.clone();
            assert_eq!(
                game.apply("vineyard-mixed-fieldsman", command).unwrap(),
                accepted
            );
            assert!(game == once, "retry cannot repeat the Fieldsman placement");
        }
        until(&mut game, settled);
        until(&mut restored, settled);
        assert!(restored == game, "saved sow body continues identically");
        assert!(game.state.trace.contains(&body));
        assert_eq!(
            game.state.players[0].card_crops.goods(),
            goods(&[(Good::Food, (4 + bonus) * u32::from(food_slots))])
        );
        assert_eq!(
            game.state.players[0].farm.crops(),
            goods(&[(Good::Grain, 7 + bonus)])
        );
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food),
            Some(&(personal[&Good::Food] - u32::from(food_slots)))
        );
        let facts = game.card_farm_facts(0);
        assert_eq!(
            (
                facts.fields,
                facts.planted_fields,
                facts.grain_fields,
                facts.grain_plantings
            ),
            (1, 1, 1, 1)
        );
        assert_eq!(facts.planted_grain, 7 + bonus);
        assert_eq!(facts.card_vegetable_fields, 0);
        assert_eq!(game.empty_crop_field_count(0), 0);
        let placements = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result, Some(LifecycleResult::CropPlacement { source, .. }) if source.card() == CardId::Fieldsman)).count();
        assert_eq!(
            placements,
            usize::from(food_slots == 1),
            "three selected stacks suppress the two-field Fieldsman bonus"
        );
        apply(&mut restored, Command::Undo { player: 0 });
        assert!(
            restored.state == checkpoint,
            "Undo restores both farm and card stacks with their seed costs"
        );
    }
}

fn food_receipts(game: &Game, from: usize, round: u8) -> Vec<&LifecycleEvent> {
    game.state.lifecycle_trace[from..].iter().filter(|event| event.round == round && event.boundary.is_none() && matches!(&event.result,
        Some(LifecycleResult::FieldReceipt { source: CropStackRef::Card { card: CardId::Vineyard, .. }, goods: received, source_player: 0, .. }) if received == &goods(&[(Good::Food, 1)]))).collect()
}

#[test]
fn o_vineyard_interaction_manure_and_ordinary_harvest_share_actual_food_receipts() {
    let mut game = fixture(&[CardId::Vineyard, CardId::Manure], &[]);
    sow(&mut game, vec![food(0), food(1)]);
    let sources = game.harvest_sources(0);
    assert_eq!(sources.len(), 2);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Manure)
        })
    });
    assert_eq!(game.state.round, 1);
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Manure)
        .unwrap()
        .key;
    let before = game.state.clone();
    let personal = game.state.players[0].inventory[&Good::Food];
    let trace_start = game.state.lifecycle_trace.len();
    let command = Command::ChooseEffect { player: 0, key };
    let accepted = game.apply("vineyard-manure", command.clone()).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(
        restored.apply("vineyard-manure", command).unwrap(),
        accepted
    );
    until(&mut game, |game| !game.has_in_flight_extra_field_harvest(0));
    until(&mut restored, |game| {
        !game.has_in_flight_extra_field_harvest(0)
    });
    assert!(
        game == restored,
        "Manure save and retry preserve exact stack receipts"
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], personal + 2);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Food, 4)])
    );
    assert_eq!(food_receipts(&game, trace_start, 1).len(), 2);
    for receipt in food_receipts(&game, trace_start, 1) {
        let Some(LifecycleResult::FieldReceipt {
            source,
            from,
            cause_event_id,
            ..
        }) = &receipt.result
        else {
            unreachable!()
        };
        assert!(sources.contains(source));
        assert_eq!(
            from,
            &GoodsSource::CropField {
                player: 0,
                source: *source
            }
        );
        assert_eq!(receipt.operation.parent_event_id, Some(*cause_event_id));
    }
    assert!(
        !game.state.lifecycle_trace[trace_start..]
            .iter()
            .any(|event| matches!(
                event.operation.target.as_str(),
                "harvest-feeding" | "harvest-breeding"
            ))
    );
    let mut undo = restored.clone();
    apply(&mut undo, Command::Undo { player: 0 });
    assert!(
        undo.state == before,
        "Undo restores the entire extra field phase"
    );
    until(&mut game, |game| {
        game.state.round == 4 && game.feeding_observation().is_some()
    });
    assert_eq!(food_receipts(&game, trace_start, 4).len(), 2);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Food, 2)])
    );
    assert_eq!(game.card_farm_facts(0).grain_plantings, 0);
    let saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(
        saved == game,
        "ordinary Food harvest survives the feeding boundary save"
    );
}

#[test]
fn o_vineyard_interaction_madonna_return_discards_food_stacks_and_undo_restores_them() {
    let mut game = fixture(
        &[CardId::Vineyard, CardId::Spices],
        &[CardId::MadonnaStatue],
    );
    sow(&mut game, vec![food(0), food(1), food(2)]);
    until(&mut game, |game| {
        settled(game) && game.state.phase == Phase::Work && game.state.current_player == Some(0)
    });
    let old_sources = game.harvest_sources(0);
    assert_eq!(old_sources.len(), 3);
    let checkpoint = game.state.clone();
    let personal = game.state.players[0].inventory.clone();
    let choice = Command::ChooseCard {
        player: 0,
        card: CardId::MadonnaStatue,
        cost: CostChoice::ReturnImprovements {
            cards: vec![CardId::Spices, CardId::Vineyard],
        },
    };
    start(&mut game, "starting_player");
    until(&mut game, |game| game.legal_actions().contains(&choice));
    let accepted = game.apply("vineyard-return", choice.clone()).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(restored.apply("vineyard-return", choice).unwrap(), accepted);
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(
        restored == game,
        "returned card continuation survives save and retry"
    );
    assert!(game.state.card_table.activation(CardId::Vineyard).is_none());
    assert!(game.state.players[0].card_crops.goods().is_empty());
    assert_eq!(
        game.state.players[0].inventory, personal,
        "returning a crop card cannot cash its stacks into personal Food"
    );
    assert!(game.harvest_sources(0).is_empty());
    assert!(
        old_sources
            .iter()
            .all(|source| game.validate_crop_source(0, *source).is_err())
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == checkpoint,
        "Undo restores the original activation and all Food stacks"
    );
    assert!(
        old_sources
            .iter()
            .all(|source| restored.validate_crop_source(0, *source).is_ok())
    );
}
