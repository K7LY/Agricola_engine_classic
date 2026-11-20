use super::*;
use crate::farm::{CellId, Crop, FarmPlan, Planting};
use crate::rounds::LifecycleResult;

fn acreage() -> CardId {
    "101105".parse().unwrap()
}

fn turnip_field() -> CardId {
    "101137".parse().unwrap()
}

#[track_caller]
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("k-fields-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                },
            )
    } else {
        let legal = game.legal_actions();
        legal.iter().find(|command| matches!(command, Command::Advance | Command::FinishAction { .. })).cloned()
            .or_else(|| ["day_laborer", "fishing", "reed_bank", "clay_pit", "forest", "p5_wood_4", "p5_clay_3", "p5_reed_stone_wood"].into_iter().find_map(|space|
                legal.iter().find(|command| matches!(command, Command::Place { space: actual, .. } if actual == space))).cloned())
            .or_else(|| game.recommend()).expect("bounded K field continuation")
    };
    apply(game, command);
}

#[track_caller]
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..3_000 {
        if ready(game) {
            return;
        }
        progress(game);
    }
    panic!("K field boundary not reached in round {}", game.state.round);
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn amount(game: &Game, good: Good) -> u32 {
    game.state.players[0]
        .inventory
        .get(&good)
        .copied()
        .unwrap_or(0)
}

fn fixture(extra: &[CardId], hand: &[CardId], field_count: usize) -> Game {
    fixture_with_foreign(extra, hand, field_count, None)
}

fn fixture_with_foreign(
    extra: &[CardId],
    hand: &[CardId],
    field_count: usize,
    foreign: Option<CardId>,
) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let active: Vec<_> = [
        CardId::Woodcutter,
        CardId::StoneCarrier,
        CardId::Stablemaster,
    ]
    .into_iter()
    .chain(extra.iter().copied())
    .collect();
    game.state.card_table = CardTable::new([
        active.iter().chain(hand).copied().collect(),
        foreign.into_iter().collect(),
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 20),
            (Good::Wood, 10),
            (Good::Clay, 10),
            (Good::Stone, 10),
            (Good::Reed, 10),
        ]);
    }
    if field_count > 0 {
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                cells: (2..2 + field_count)
                    .map(|index| CellId::try_from(index as u8).unwrap())
                    .collect(),
                source: PlowSource::Ordinary,
            })
            .unwrap()
            .0;
    }
    for card in active {
        let farm = game.card_farm_facts(0);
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
        game.state
            .card_table
            .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    if let Some(card) = foreign {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                1,
                card,
                &game.state.players[1].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game
}

fn card_plant(card: CardId, slot: u8, crop: Crop) -> Planting {
    Planting {
        site: SowSite::Card { card, slot },
        crop,
    }
}

fn farm_plant(crop: Crop) -> Planting {
    Planting {
        site: CellId::try_from(2).unwrap().into(),
        crop,
    }
}

fn sow(plantings: Vec<Planting>) -> Command {
    farm_command(FarmPlan::Sow { plantings })
}

fn farm_command(plan: FarmPlan) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 0,
        plan,
        room_costs: vec![],
        wood_carver: None,
        decline_hedge_keeper: false,
        renovation_cost: None,
    }
}

fn snapshot(game: &Game) -> Game {
    let value = serde_json::to_value(game).unwrap();
    let restored: Game = serde_json::from_value(value).unwrap();
    assert!(
        restored == *game,
        "snapshot changed the complete K field game"
    );
    restored
}

fn reject(game: &mut Game, id: &str, command: Command) {
    let before = game.clone();
    assert!(game.apply(id, command).is_err());
    assert!(*game == before, "rejected sowing changed the complete game");
}

fn play_turnip(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let play = Command::ChooseCard {
        player: 0,
        card: turnip_field(),
        cost: CostChoice::Resources,
    };
    until(game, |g| g.legal_actions().contains(&play));
    apply(game, play);
    until(game, |g| {
        settled(g)
            || g.state.pending.as_ref().is_some_and(|pending| {
                pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
            })
    });
}

fn ordinary_sow(game: &mut Game) {
    begin_ordinary_sow(game);
    until(game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
}

fn begin_ordinary_sow(game: &mut Game) {
    until(game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(command,
        Command::Place { player: 0, space, .. } if space == "sow_and_bake")
        })
    });
    let place = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player: 0, space, .. } if space == "sow_and_bake")
        })
        .unwrap();
    apply(game, place);
}

fn mixed_game(hand: &[CardId]) -> Game {
    let mut game = fixture(
        &[acreage()],
        &[vec![turnip_field()], hand.to_vec()].concat(),
        1,
    );
    game.state.players[0].inventory.insert(Good::Grain, 5);
    game.state.players[0].inventory.insert(Good::Vegetable, 2);
    play_turnip(&mut game);
    game
}

fn mixed_plantings() -> Vec<Planting> {
    vec![
        card_plant(acreage(), 1, Crop::Grain),
        card_plant(turnip_field(), 0, Crop::Vegetable),
        farm_plant(Crop::Grain),
        card_plant(acreage(), 0, Crop::Grain),
    ]
}

#[test]
fn k_card_fields_printed_definitions_and_turnip_whole_sow_are_supported() {
    for (card, occupations, points, crop, slots) in [
        (acreage(), 1, 0, farm::Crop::Grain, 2),
        (turnip_field(), 3, 1, farm::Crop::Vegetable, 1),
    ] {
        let definition = cards::card(card).expect("the printed K card executes");
        assert_eq!(definition.kind, cards::CardKind::MinorImprovement);
        assert_eq!(
            definition.cost,
            cards::CardCost::Resources {
                goods: Inventory::new()
            }
        );
        assert_eq!(
            definition.prerequisite,
            cards::Prerequisite::Occupations {
                minimum: occupations
            }
        );
        assert_eq!(definition.printed_points, points);
        assert_eq!(
            definition.modifiers,
            vec![cards::Modifier::CardCropField { crop, slots }]
        );
        assert_eq!(cards::metadata(card).deck, Some(cards::Deck::K));
        assert!(CardId::IMPLEMENTED.contains(&card));
    }
    assert!(cards::on_play(acreage(), 1).unwrap().is_empty());
    assert_eq!(
        cards::on_play(turnip_field(), 1).unwrap(),
        vec![cards::Effect::ImmediateAction {
            source: turnip_field(),
            action: cards::GrantedAction::Sow {
                maximum_plantings: None,
                crop: None
            },
            optional: true,
        }]
    );
}

#[test]
fn k_card_fields_planted_grain_sites_satisfy_crop_prerequisites() {
    for (card, farm) in [
        (
            "115038".parse::<CardId>().unwrap(),
            cards::FarmFacts {
                grain_plantings: 1,
                ..Default::default()
            },
        ),
        (
            "101101".parse().unwrap(),
            cards::FarmFacts {
                fields: 2,
                planted_fields: 2,
                vegetable_fields: 2,
                grain_plantings: 2,
                ..Default::default()
            },
        ),
        (
            "101099".parse().unwrap(),
            cards::FarmFacts {
                fields: 1,
                planted_fields: 1,
                grain_fields: 1,
                grain_plantings: 3,
                planted_grain: 3,
                ..Default::default()
            },
        ),
    ] {
        let context = cards::PlayPlanContext {
            owned_cards: &[acreage()],
            occupations: 3,
            other_player_occupations: &[],
            farm,
            occupation_food_cost: None,
            round: 1,
        };
        assert!(
            cards::plan_play(card, &context, CostChoice::Resources).is_ok(),
            "{card:?}: planted physical and card crop sites meet the printed prerequisite"
        );
    }
    for (card, grain, vegetables) in [
        (CardId::Orchard, 0, 0),
        (CardId::AnimalFeed, 1, 2),
        (CardId::StrawThatchedRoof, 2, 0),
    ] {
        let context = cards::PlayPlanContext {
            owned_cards: &[acreage()],
            occupations: 3,
            other_player_occupations: &[],
            farm: cards::FarmFacts {
                fields: vegetables,
                planted_fields: vegetables,
                grain_plantings: grain,
                vegetable_fields: vegetables,
                ..Default::default()
            },
            occupation_food_cost: None,
            round: 1,
        };
        assert!(
            cards::plan_play(card, &context, CostChoice::Resources).is_err(),
            "capacity does not create missing planted crops"
        );
    }
    for physical in [0, 1] {
        let farm = cards::FarmFacts {
            fields: physical,
            grain_fields: physical,
            grain_plantings: 2,
            card_vegetable_fields: 1,
            planted_fields: physical,
            ..Default::default()
        };
        // These printed payouts count planted farmyard fields separately from prerequisites.
        for card in [CardId::Orchard, CardId::PlumPatch] {
            let schedule = cards::initial_conditional_schedule(card, 1, farm, false).unwrap();
            if physical == 0 {
                assert!(schedule.is_none());
            } else {
                assert!(
                    matches!(schedule, Some(cards::Effect::CreateReservations { receipts, .. })
                if receipts.len() == 1 && receipts[0].round == 2 && receipts[0].goods == goods(&[(Good::Food, 1)]))
                );
            }
        }
        let effects = cards::on_play_with_facts(
            CardId::PlentifulFields,
            1,
            cards::OnPlayFacts {
                farm,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            effects,
            if physical == 0 {
                vec![]
            } else {
                vec![cards::Effect::Receive {
                    source: CardId::PlentifulFields,
                    goods: goods(&[(Good::Food, 1)]),
                }]
            }
        );
    }
}

#[test]
fn k_card_fields_real_turnip_play_sows_all_owned_sites_and_preserves_sources_and_seed_body() {
    let mut game = mixed_game(&[]);
    let turnip = game
        .state
        .card_table
        .rule_source(0, turnip_field())
        .unwrap();
    let acreage = game.state.card_table.rule_source(0, acreage()).unwrap();
    let parent = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .suspended_pending
        .as_ref()
        .unwrap();
    assert_eq!(parent.card_event_id, Some(turnip.activation_event_id()));
    assert!(
        parent
            .card_result
            .as_ref()
            .is_some_and(|result| result.card == turnip_field())
    );
    assert!(matches!(
        game.state.pending.as_ref().unwrap().completion,
        PendingCompletion::ImmediateCardEffect { optional: true }
    ));
    let before_farm = game.state.players[0].farm.clone();
    let command = sow(mixed_plantings());
    let receipt = game.apply("turnip-whole-sow", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("turnip-whole-sow", command).unwrap(), receipt);
    assert!(game == once, "retry repeated seed selection");
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::FarmBody)
    });
    assert_eq!(amount(&game, Good::Grain), 5);
    assert_eq!(amount(&game, Good::Vegetable), 2);
    let mut restored = snapshot(&game);
    let receipt = game.apply("mixed-seed-body", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("mixed-seed-body", Command::Advance).unwrap(),
        receipt
    );
    assert!(game == once, "retry consumed seeds twice");
    assert_eq!(
        restored.apply("mixed-seed-body", Command::Advance).unwrap(),
        receipt
    );
    assert_eq!(amount(&game, Good::Grain), 2);
    assert_eq!(amount(&game, Good::Vegetable), 1);
    let body = game.state.trace.last().unwrap();
    assert_eq!(body.stage, Stage::FarmBody);
    let fact = body.farm.as_ref().unwrap();
    assert_eq!(fact.cost, goods(&[(Good::Grain, 3), (Good::Vegetable, 1)]));
    assert_eq!(
        fact.sow_sources
            .iter()
            .map(|source| source.source)
            .collect::<Vec<_>>(),
        vec![acreage, turnip, acreage]
    );
    let sow_id = body.operation.as_ref().unwrap().event_id;
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(game == restored, "saved mixed seed Body diverged");
    assert!(
        game.state.trace.iter().all(|event| event
            .operation
            .as_ref()
            .is_none_or(|operation| operation.target != "goods-pay"
                || operation.parent_event_id != Some(sow_id))),
        "sowing consumes seeds in its Body rather than creating a payment child"
    );
    let crops = &game.state.players[0].card_crops;
    let grains = &crops.stacks()[&acreage.card()];
    assert_eq!(grains.len(), 2);
    assert_ne!(grains[&0].id, grains[&1].id);
    for slot in [0, 1] {
        assert_eq!(grains[&slot].source, acreage);
        assert_eq!(grains[&slot].crop, Crop::Grain);
        assert_eq!(grains[&slot].count, 3);
    }
    assert_eq!(crops.stacks()[&turnip_field()][&0].source, turnip);
    assert_eq!(crops.stacks()[&turnip_field()][&0].count, 2);
    assert_eq!(game.state.players[0].farm.fields(), before_farm.fields());
    assert_eq!(
        game.state.players[0].farm.crops(),
        goods(&[(Good::Grain, 3)])
    );
    assert_eq!(game.card_farm_facts(0).fields, 1);
    assert_eq!(game.card_farm_facts(0).grain_plantings, 3);
    assert_eq!(game.card_farm_facts(0).card_vegetable_fields, 1);
}

#[test]
fn k_card_fields_invalid_species_slots_duplicates_foreign_and_unfunded_plans_are_atomic() {
    let mut game = mixed_game(&[]);
    for (index, plantings) in [
        vec![card_plant(acreage(), 0, Crop::Vegetable)],
        vec![card_plant(turnip_field(), 0, Crop::Grain)],
        vec![card_plant(acreage(), 2, Crop::Grain)],
        vec![card_plant(turnip_field(), 1, Crop::Vegetable)],
        vec![
            card_plant(acreage(), 0, Crop::Grain),
            card_plant(acreage(), 0, Crop::Grain),
        ],
        vec![card_plant(CardId::Beanfield, 0, Crop::Vegetable)],
    ]
    .into_iter()
    .enumerate()
    {
        reject(&mut game, &format!("invalid-site-{index}"), sow(plantings));
    }
    let valid = sow(vec![card_plant(acreage(), 0, Crop::Grain)]);
    apply(&mut game, valid);
    until(&mut game, settled);
    assert_eq!(amount(&game, Good::Grain), 4);
    assert_eq!(
        game.state.players[0].card_crops.stacks()[&acreage()][&0].count,
        3
    );

    let mut one_seed = fixture(&[acreage()], &[turnip_field()], 0);
    one_seed.state.players[0].inventory.insert(Good::Grain, 1);
    play_turnip(&mut one_seed);
    reject(
        &mut one_seed,
        "two-slots-one-seed",
        sow(vec![
            card_plant(acreage(), 0, Crop::Grain),
            card_plant(acreage(), 1, Crop::Grain),
        ]),
    );
    apply(
        &mut one_seed,
        sow(vec![card_plant(acreage(), 1, Crop::Grain)]),
    );
    until(&mut one_seed, settled);
    assert_eq!(amount(&one_seed, Good::Grain), 0);
    assert_eq!(
        one_seed.state.players[0].card_crops.stacks()[&acreage()].len(),
        1
    );
}

#[test]
fn k_card_fields_turnip_optional_sow_declines_skips_without_seeds_and_can_sow_only_grain_elsewhere()
{
    for mode in [0, 1, 2] {
        let mut game = fixture(&[acreage()], &[turnip_field()], 0);
        if mode > 0 {
            game.state.players[0].inventory.insert(Good::Grain, 1);
        }
        play_turnip(&mut game);
        if mode == 0 {
            assert!(settled(&game), "no seed/site pair creates no empty child");
        } else if mode == 1 {
            assert!(
                game.legal_actions()
                    .contains(&Command::FinishAction { player: 0 })
            );
            apply(&mut game, Command::FinishAction { player: 0 });
        } else {
            apply(&mut game, sow(vec![card_plant(acreage(), 0, Crop::Grain)]));
        }
        until(&mut game, settled);
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&turnip_field())
        );
        assert!(
            !game.state.players[0]
                .card_crops
                .stacks()
                .contains_key(&turnip_field())
        );
        assert_eq!(
            game.state.players[0]
                .card_crops
                .goods()
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            if mode == 2 { 3 } else { 0 }
        );
        assert_eq!(amount(&game, Good::Grain), u32::from(mode == 1));
        let plays =
            game.state
                .trace
                .iter()
                .filter(|event| {
                    event.stage == Stage::CardBody
                        && event.card.as_ref().is_some_and(|fact| {
                            fact.card == turnip_field() && fact.result.is_some()
                        })
                })
                .count();
        assert_eq!(plays, 1);
    }
}

#[test]
fn k_card_fields_fieldsman_forecast_and_actual_after_count_the_whole_sow_without_card_adjacency() {
    for count in 1..=3 {
        let mut game = fixture(
            &[acreage(), CardId::Fieldsman, CardId::PlanterBox],
            &[turnip_field()],
            1,
        );
        game.state.players[0].inventory.insert(Good::Grain, 3);
        play_turnip(&mut game);
        let plantings = match count {
            1 => vec![card_plant(acreage(), 0, Crop::Grain)],
            2 => vec![
                card_plant(acreage(), 0, Crop::Grain),
                farm_plant(Crop::Grain),
            ],
            _ => vec![
                card_plant(acreage(), 0, Crop::Grain),
                card_plant(acreage(), 1, Crop::Grain),
                farm_plant(Crop::Grain),
            ],
        };
        let plan = FarmPlan::Sow { plantings };
        let (forecast_farm, cost, forecast) = game
            .plan_farm_with_crops(0, &game.state.players[0].farm, &plan, None)
            .unwrap();
        let (body_farm, body_cost, body) = game
            .plan_farm_crop_body(0, &game.state.players[0].farm, &plan, None)
            .unwrap();
        assert_eq!(cost, goods(&[(Good::Grain, count)]));
        assert_eq!(cost, body_cost);
        let card_sites = if count == 3 { 2 } else { 1 };
        let extra = 3 - count;
        let forecast = forecast.unwrap();
        let body = body.unwrap();
        assert_eq!(
            body.card_crops.goods(),
            goods(&[(Good::Grain, card_sites * 3)])
        );
        assert_eq!(
            forecast.card_crops.goods(),
            goods(&[(Good::Grain, card_sites * (3 + extra))])
        );
        assert_eq!(
            body_farm.crops().get(&Good::Grain).copied().unwrap_or(0),
            if count == 1 { 0 } else { 5 }
        );
        assert_eq!(
            forecast_farm
                .crops()
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            if count == 1 { 0 } else { 5 + extra }
        );
        apply(&mut game, farm_command(plan));
        until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FarmAfter)
        });
        assert_eq!(game.state.players[0].card_crops, body.card_crops);
        assert_eq!(game.state.players[0].farm, body_farm);
        assert_eq!(amount(&game, Good::Grain), 3 - count);
        let mut restored = snapshot(&game);
        until(&mut game, settled);
        until(&mut restored, settled);
        assert!(game == restored, "saved Fieldsman After diverged");
        assert_eq!(game.state.players[0].card_crops, forecast.card_crops);
        assert_eq!(game.state.players[0].farm, forecast_farm);
        let bonuses: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none()
            && matches!(&event.result, Some(LifecycleResult::CropPlacement { source, amount, .. })
                if source.source.card() == CardId::Fieldsman && *amount == extra)).collect();
        assert_eq!(bonuses.len(), usize::from(extra > 0));
    }
}

#[test]
fn k_card_fields_acreage_slots_accept_successive_sows_and_each_harvest_once() {
    let mut game = fixture(&[acreage()], &[turnip_field()], 0);
    game.state.players[0].inventory.insert(Good::Grain, 2);
    play_turnip(&mut game);
    apply(&mut game, sow(vec![card_plant(acreage(), 0, Crop::Grain)]));
    until(&mut game, settled);
    let first = game.state.players[0].card_crops.stacks()[&acreage()][&0].clone();
    ordinary_sow(&mut game);
    reject(
        &mut game,
        "occupied-acreage-slot",
        sow(vec![card_plant(acreage(), 0, Crop::Grain)]),
    );
    apply(&mut game, sow(vec![card_plant(acreage(), 1, Crop::Grain)]));
    until(&mut game, settled);
    let slots = &game.state.players[0].card_crops.stacks()[&acreage()];
    assert_eq!(slots[&0], first);
    assert_ne!(slots[&1].id, first.id);
    assert_eq!(slots[&1].source, first.source);
    assert_eq!(slots[&1].count, 3);
    assert_eq!(amount(&game, Good::Grain), 0);
    let sources = game.harvest_sources(0);
    assert_eq!(sources.len(), 2);
    until(&mut game, |g| {
        g.state.round == 4
            && g.feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(amount(&game, Good::Grain), 2);
    let slots = &game.state.players[0].card_crops.stacks()[&acreage()];
    assert_eq!(slots[&0].count, 2);
    assert_eq!(slots[&1].count, 2);
    for source in sources {
        let receipts: Vec<_> = game.state.lifecycle_trace.iter().filter(|event|
            event.boundary.is_none() && matches!(&event.result,
                Some(LifecycleResult::CropHarvest { source: actual, source_player: 0, goods: received, .. })
                    if *actual == source && received == &goods(&[(Good::Grain, 1)]))
        ).collect();
        assert_eq!(
            receipts.len(),
            1,
            "each independently addressed Acreage stack harvests once"
        );
    }
    snapshot(&game);
}

#[test]
fn k_card_fields_capacity_keeps_generic_grain_fields_scarecrow_and_existing_smallholder_contract() {
    for (source, generic_fields) in [
        (acreage(), true),
        (turnip_field(), false),
        (CardId::Copse, false),
        (CardId::Forester, false),
        (CardId::Vineyard, false),
    ] {
        let game = fixture(&[source], &[], 0);
        let owned: Vec<_> = game
            .state
            .card_table
            .active_owned(0)
            .unwrap()
            .iter()
            .copied()
            .collect();
        let context = cards::PlayPlanContext {
            owned_cards: &owned,
            occupations: 3,
            other_player_occupations: &[],
            farm: game.card_farm_facts(0),
            occupation_food_cost: None,
            round: 1,
        };
        assert_eq!(
            cards::plan_play(CardId::Hayrick, &context, CostChoice::Resources).is_ok(),
            generic_fields
        );
        assert!(
            cards::plan_play(CardId::Orchard, &context, CostChoice::Resources).is_err(),
            "empty capacity is not a planted crop"
        );
        assert_eq!(context.farm.fields, 0);
    }
    // Preserve the existing adopted capacity contract for Smallholder.
    for (physical, borrowed) in [(0, false), (1, false), (0, true), (1, true)] {
        let extra = if borrowed {
            vec![
                CardId::JackOfAllTrades,
                acreage(),
                CardId::Copse,
                CardId::Vineyard,
            ]
        } else {
            vec![
                acreage(),
                CardId::Smallholder,
                CardId::Copse,
                CardId::Vineyard,
            ]
        };
        let mut game = fixture_with_foreign(
            &extra,
            &[],
            physical,
            borrowed.then_some(CardId::Smallholder),
        );
        game.state.players[0].inventory.insert(Good::Grain, 1);
        let lease = if borrowed {
            begin_ordinary_sow(&mut game);
            until(&mut game, |g| {
                g.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::JackOfAllTrades)
                })
            });
            let key = game
                .timing_observation()
                .unwrap()
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::JackOfAllTrades)
                .unwrap()
                .key;
            let food = amount(&game, Good::Food);
            apply(
                &mut game,
                Command::ChooseEffectOption {
                    player: 0,
                    key,
                    option: EffectOption::BorrowOccupation {
                        owner: 1,
                        card: CardId::Smallholder,
                    },
                },
            );
            until(&mut game, |g| {
                g.state.card_table.occupation_lease().is_some()
            });
            assert_eq!(amount(&game, Good::Food), food - 1);
            let lease = game.state.card_table.occupation_lease().unwrap();
            until(&mut game, |g| {
                g.state.lifecycle.is_empty()
                    && g.state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            });
            assert_eq!(game.state.card_table.occupation_lease(), Some(lease));
            assert!(game.state.card_table.rule_source_live(lease.rule_source()));
            Some(lease)
        } else {
            ordinary_sow(&mut game);
            None
        };
        let plan = FarmPlan::SowWithSmallholder {
            plantings: vec![card_plant(acreage(), 0, Crop::Grain)],
        };
        assert!(
            game.state.lifecycle.is_empty(),
            "physical fields={physical}, borrowed={borrowed}: sowing waits for the borrowing lifecycle to finish"
        );
        if physical == 0 {
            let sources = game.sow_sources(0, &plan);
            if let Some(lease) = lease {
                assert!(
                    sources
                        .iter()
                        .any(|source| source.source == lease.rule_source())
                );
            }
            apply(&mut game, farm_command(plan));
        } else {
            reject(&mut game, "capacity-three-smallholder", farm_command(plan));
            apply(&mut game, sow(vec![card_plant(acreage(), 0, Crop::Grain)]));
        }
        until(&mut game, settled);
        assert_eq!(
            game.state.players[0].card_crops.stacks()[&acreage()][&0].count,
            if physical == 0 { 4 } else { 3 }
        );
        assert_eq!(amount(&game, Good::Grain), 0);
        if let Some(lease) = lease {
            assert!(game.state.card_table.occupation_lease().is_none());
            assert!(!game.state.card_table.rule_source_live(lease.rule_source()));
        }
    }

    let mut paired = fixture(&[acreage(), CardId::Scarecrow], &[turnip_field()], 1);
    paired.state.players[0].inventory.insert(Good::Grain, 4);
    play_turnip(&mut paired);
    let plan = FarmPlan::SowWithScarecrow {
        plantings: vec![
            farm_plant(Crop::Grain),
            card_plant(acreage(), 0, Crop::Grain),
            card_plant(acreage(), 1, Crop::Grain),
        ],
        cell: CellId::try_from(2).unwrap(),
        smallholder: false,
    };
    apply(&mut paired, farm_command(plan));
    until(&mut paired, settled);
    let facts = paired.card_farm_facts(0);
    assert_eq!(facts.fields, 1);
    assert_eq!(facts.additional_crop_fields, 1);
    assert_eq!(facts.grain_plantings, 4);
    assert_eq!(
        paired.state.players[0].card_crops.stacks()[&acreage()].len(),
        2
    );
    assert_eq!(
        paired.state.players[0].farm.crops(),
        goods(&[(Good::Grain, 6)])
    );
    assert_eq!(amount(&paired, Good::Grain), 0);
    assert_eq!(amount(&paired, Good::Wood), 9);
    let owned: Vec<_> = paired
        .state
        .card_table
        .active_owned(0)
        .unwrap()
        .iter()
        .copied()
        .collect();
    let context = cards::PlayPlanContext {
        owned_cards: &owned,
        occupations: 3,
        other_player_occupations: &[],
        farm: facts,
        occupation_food_cost: None,
        round: 1,
    };
    for card in [
        CardId::SleepingCorner,
        CardId::AnimalFeed,
        CardId::StrawThatchedRoof,
    ] {
        assert!(cards::plan_play(card, &context, CostChoice::Resources).is_ok());
    }
}

#[test]
fn k_card_fields_real_return_clears_crops_capacity_and_old_harvest_references() {
    let mut game = mixed_game(&[CardId::MadonnaStatue]);
    apply(&mut game, sow(mixed_plantings()));
    until(&mut game, settled);
    let old_sources = [
        game.state.card_table.rule_source(0, acreage()).unwrap(),
        game.state
            .card_table
            .rule_source(0, turnip_field())
            .unwrap(),
    ];
    let old_harvest: Vec<_> = game
        .harvest_sources(0)
        .into_iter()
        .filter(|source| matches!(source, CropStackRef::Card { .. }))
        .collect();
    assert_eq!(old_harvest.len(), 3);
    until(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(command,
        Command::Place { player: 0, space, .. } if space == "starting_player")
        })
    });
    let place = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player: 0, space, .. } if space == "starting_player")
        })
        .unwrap();
    apply(&mut game, place);
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::MadonnaStatue,
        cost: CostChoice::ReturnImprovements {
            cards: vec![acreage(), turnip_field()],
        },
    };
    until(&mut game, |g| g.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, settled);
    assert!(game.state.players[0].card_crops.goods().is_empty());
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::MadonnaStatue)
    );
    for source in old_sources {
        assert!(!game.state.card_table.rule_source_live(source));
    }
    for reference in old_harvest {
        let before = game.state.players[0].card_crops.clone();
        assert!(game.state.players[0].card_crops.harvest(reference).is_err());
        assert_eq!(game.state.players[0].card_crops, before);
    }
    assert!(
        game.plan_farm_with_crops(
            0,
            &game.state.players[0].farm,
            &FarmPlan::Sow {
                plantings: vec![card_plant(acreage(), 0, Crop::Grain)]
            },
            None
        )
        .is_err()
    );
    assert_eq!(
        crate::crop_fields::card_crop_field_capacity(
            game.state
                .card_table
                .active_owned(0)
                .unwrap()
                .iter()
                .copied(),
            Some(Crop::Grain)
        ),
        0
    );
    snapshot(&game);
}

fn assert_replay(game: &Game) {
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "public replay changed raw State"
    );
    assert_eq!(replay.record(), record);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        let mut rebuilt = replay.game().observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        rebuilt.undo_available_for = None;
        rebuilt.undo_barrier_warning = None;
        assert!(
            serde_json::to_value(live).unwrap() == serde_json::to_value(rebuilt).unwrap(),
            "viewer {viewer}: replay changed the complete observation"
        );
    }
}

#[test]
fn k_card_fields_natural_ek_paid_prerequisite_card_play_and_seed_sow_replay_before_real_undo() {
    let (seed, occupation) = (0..20_000)
        .find_map(|seed| {
            let setup =
                setup::deal_cards_from_pool(seed, &[cards::Deck::E, cards::Deck::K], None).unwrap();
            if !setup.hands[0].contains(&acreage()) {
                return None;
            }
            setup.hands[0]
                .iter()
                .copied()
                .find(|&card| {
                    cards::card(card).is_ok_and(|definition| {
                        definition.kind == cards::CardKind::Occupation
                            && definition.additional_play_cost.is_empty()
                            && definition.self_before_payment_receipt.is_empty()
                            && definition.prerequisite == cards::Prerequisite::None
                            && definition.abilities.is_empty()
                            && definition.modifiers.iter().all(|modifier| {
                                matches!(modifier, cards::Modifier::EndScore { .. })
                            })
                            && cards::on_play(card, 1).is_ok_and(|effects| effects.is_empty())
                    })
                })
                .map(|occupation| (seed, occupation))
        })
        .expect("bounded natural E/K deal with Acreage and a normal paid prerequisite");
    let mut game = Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::K]).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    let play = Command::ChooseCard {
        player: 0,
        card: occupation,
        cost: CostChoice::Resources,
    };
    until(&mut game, |g| g.legal_actions().contains(&play));
    apply(&mut game, play);
    until(&mut game, settled);
    assert_eq!(amount(&game, Good::Food), 1);
    until(&mut game, |g| {
        g.state.current_player == Some(0) && settled(g)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "grain_seeds".into(),
        },
    );
    until(&mut game, settled);
    assert_eq!(amount(&game, Good::Grain), 1);
    until(&mut game, |g| {
        g.state.round == 2 && g.state.current_player == Some(0) && settled(g)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let play = Command::ChooseCard {
        player: 0,
        card: acreage(),
        cost: CostChoice::Resources,
    };
    until(&mut game, |g| g.legal_actions().contains(&play));
    let mut restored = snapshot(&game);
    restored.validate().unwrap();
    let receipt = game.apply("normal-acreage-card", play.clone()).unwrap();
    assert_eq!(
        game.apply("normal-acreage-card", play.clone()).unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("normal-acreage-card", play).unwrap(),
        receipt
    );
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(game == restored, "saved natural Acreage play diverged");
    let source = game.state.card_table.rule_source(0, acreage()).unwrap();
    until(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(command,
        Command::Place { player: 0, space, .. } if space == "sow_and_bake")
        })
    });
    let before_sow = game.state.clone();
    begin_ordinary_sow(&mut game);
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let command = sow(vec![card_plant(acreage(), 1, Crop::Grain)]);
    let receipt = game.apply("normal-acreage-sow", command.clone()).unwrap();
    assert_eq!(game.apply("normal-acreage-sow", command).unwrap(), receipt);
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::FarmBody)
    });
    assert_eq!(amount(&game, Good::Grain), 1);
    let mut restored = snapshot(&game);
    restored.validate().unwrap();
    let receipt = game
        .apply("normal-acreage-seed-body", Command::Advance)
        .unwrap();
    assert_eq!(
        game.apply("normal-acreage-seed-body", Command::Advance)
            .unwrap(),
        receipt
    );
    assert_eq!(
        restored
            .apply("normal-acreage-seed-body", Command::Advance)
            .unwrap(),
        receipt
    );
    let body = game.state.trace.last().unwrap();
    assert_eq!(body.stage, Stage::FarmBody);
    assert_eq!(body.farm.as_ref().unwrap().cost, goods(&[(Good::Grain, 1)]));
    assert_eq!(
        body.farm
            .as_ref()
            .unwrap()
            .sow_sources
            .iter()
            .map(|source| source.source)
            .collect::<Vec<_>>(),
        vec![source]
    );
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(game == restored, "saved natural seed Body diverged");
    assert_eq!(amount(&game, Good::Grain), 0);
    let slots = &game.state.players[0].card_crops.stacks()[&acreage()];
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[&1].source, source);
    assert_eq!(slots[&1].count, 3);
    assert_eq!(game.state.players[0].farm.fields().len(), 0);
    assert_eq!(
        game.calculate_outcome().scores[0].farm.fields,
        Farm::new().score(&Inventory::new()).fields
    );
    game.validate().unwrap();
    assert_replay(&game);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before_sow,
        "last real Undo changed the complete pre-sow-placement State"
    );
}
