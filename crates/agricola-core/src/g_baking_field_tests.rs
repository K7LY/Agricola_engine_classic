use super::*;
#[test]
fn g_baking_field_printed_contract() {
    let card = cards::card(CardId::try_from(108063).unwrap()).expect("Baking Field executes");
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(card.printed_points, 0);
    assert_eq!(
        crop_fields::card_cultivation(card.id),
        Some(crop_fields::CardCultivationRule {
            crops: crop_fields::CultivationCrops::Only(farm::Crop::Grain),
            slots: 1,
            is_field: true,
            between_fields: false,
        })
    );
}
use farm::{CellId, Crop, Farm, FarmPlan, Planting};
fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("baking-field-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..240 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = actions.iter().find(|c|matches!(c, Command::FinishTiming{..}|Command::FinishAction{..}|Command::FinishBake{..})).cloned()
            .or_else(|| actions.iter().find(|c|matches!(c,Command::Place{space,..} if ["clay_pit","reed_bank","fishing","traveling_players","day_laborer","p5_wood_4"].contains(&space.as_str()))).cloned())
            .or_else(||game.recommend()).expect("Baking Field progresses");
        apply(game, command);
    }
    panic!("Baking Field boundary absent");
}
fn activate(game: &mut Game, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &goods(&[
                (Good::Clay, 100),
                (Good::Stone, 100),
                (Good::Wood, 100),
                (Good::Food, 100),
            ]),
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}
fn fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Academic,
            CardId::BakingField,
            CardId::Almanac,
            CardId::HarvestFeast,
            CardId::WoodCutter,
            CardId::MadonnaStatue,
            CardId::Canoe,
            CardId::Vegetarian,
            CardId::FoodCritic,
            CardId::Pilgrim,
        ],
        vec![CardId::HarvestHelper],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in [CardId::Academic, CardId::ClayOven, CardId::BakingField] {
        activate(&mut game, card);
    }
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::BakingField)
        .unwrap();
    game.state.players[0]
        .card_crops
        .sow(source, 0, Crop::Grain, 0)
        .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Grain, 4), (Good::Wood, 1), (Good::Stone, 1)]);
    game
}
fn critic_markers(game: &Game) -> std::collections::BTreeSet<Good> {
    let source = game.state.card_table.rule_source(0, CardId::FoodCritic);
    game.state
        .card_animal_states
        .iter()
        .find(|state| Some(state.source) == source)
        .map(|state| match &state.holding {
            crate::card_animals::CardAnimalHolding::DistinctMarkers { goods } => goods.clone(),
            _ => panic!("Food Critic marker type"),
        })
        .unwrap_or_default()
}
fn start_card(game: &mut Game, card: CardId) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let choose = Command::ChooseCard {
        player: 0,
        card,
        cost: CostChoice::Resources,
    };
    drive(game, |g| g.legal_actions().contains(&choose));
    apply(game, choose);
}
#[test]
fn g_baking_field_almanac_actual_receipt_limits_grain_and_bakes_before_receipt_end() {
    let mut game = fixture();
    activate(&mut game, CardId::Vegetarian);
    activate(&mut game, CardId::FoodCritic);
    let source = game.harvest_sources(0)[0];
    start_card(&mut game, CardId::Almanac);
    drive(&mut game, |g| g.baking_observation().is_some());
    let observation = game.baking_observation().unwrap();
    assert_eq!(
        observation.source,
        BakingSource::CropReceipt { source, grain: 1 }
    );
    assert!(!observation.may_decline);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 5);
    let bake = observation.operation.unwrap();
    assert_eq!(bake.parent_event_id, Some(observation.cause.event_id));
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|e| e.operation == observation.cause && e.boundary == Some(Boundary::End))
    );
    for command in [
        Command::FinishBake { player: 0 },
        Command::ConvertForcedGrain {
            player: 0,
            amount: 1,
        },
        Command::ConvertRaw {
            player: 0,
            good: Good::Grain,
            amount: 1,
        },
        Command::ConvertCard {
            player: 0,
            card: CardId::ClayOven,
            recipe_index: 0,
            units: 2,
        },
    ] {
        let before = game.clone();
        assert!(game.apply("invalid-forced-bake", command).is_err());
        assert_eq!(game, before);
    }
    let command = Command::ConvertCard {
        player: 0,
        card: CardId::ClayOven,
        recipe_index: 0,
        units: 1,
    };
    game.begin_attempt(0);
    let before = game.state.clone();
    let transition = game.apply("forced-bake", command.clone()).unwrap();
    let encoded = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored.apply("forced-bake", command).unwrap(), transition);
    assert_eq!(serde_json::to_string(&restored).unwrap(), encoded);
    drive(&mut restored, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    assert_eq!(restored.state.players[0].inventory[&Good::Grain], 4);
    assert_eq!(restored.state.players[0].inventory[&Good::Food], 6);
    assert_eq!(
        restored.baking_observation().unwrap().conversions[0]
            .operation
            .parent_event_id,
        Some(bake.event_id)
    );
    let completed = restored.clone();
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    let mut game = completed;
    apply(&mut game, Command::FinishBake { player: 0 });
    drive(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing.choices.iter().any(|choice| {
                choice.source_card == CardId::FoodCritic
                    && choice.effect
                        == rule_actions::TimingEffect::StoreDistinctMarker { good: Good::Grain }
            })
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| {
            choice.source_card == CardId::FoodCritic
                && choice.effect
                    == rule_actions::TimingEffect::StoreDistinctMarker { good: Good::Grain }
        })
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: timing.player,
            key,
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        critic_markers(&game),
        std::collections::BTreeSet::from([Good::Grain])
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|e| e.operation == bake
                && e.boundary == Some(Boundary::End)
                && matches!(e.result, Some(LifecycleResult::Baking { grain: 1, .. })))
    );
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|e| matches!(e.result, Some(LifecycleResult::CropHarvest { .. })))
    );
    assert_eq!(
        game.state.players[0].card_crops.stacks()[&CardId::BakingField][&0].count,
        2
    );
}
#[test]
fn g_baking_field_pilgrim_preserves_grain_needed_for_current_and_suspended_bakes() {
    let mut game = fixture();
    activate(&mut game, CardId::Pilgrim);
    start_card(&mut game, CardId::Almanac);
    drive(&mut game, |g| g.baking_observation().is_some());
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 5);
    assert_eq!(game.forced_baking_remaining(0), Some(1));
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::Pilgrim)
        .unwrap();
    let return_grain = |amount| Command::ReturnPersonalGood {
        player: 0,
        source,
        good: Good::Grain,
        amount,
    };
    let too_much = return_grain(5);
    assert!(!game.legal_actions().contains(&too_much));
    let before = game.clone();
    assert!(
        game.apply("return-required-baking-grain", too_much)
            .is_err()
    );
    assert_eq!(game, before);
    assert!(game.legal_actions().contains(&return_grain(4)));
    assert_eq!(
        game.observe(0)
            .unwrap()
            .personal_return_domain
            .unwrap()
            .maximums
            .get(&Good::Grain),
        Some(&4)
    );

    // This deliberately constructs the nested boundary to verify the suspended
    // reservation; Master Baker triggers only after the parent has finished.
    let mut nested = game.clone();
    let cause = nested.baking_observation().unwrap().operation.unwrap();
    nested
        .offer_oven_bake(1, CardId::ClayOven, cause, None)
        .unwrap();
    assert_eq!(nested.baking_observation().unwrap().player, 1);
    assert!(!nested.legal_actions().contains(&return_grain(5)));
    assert!(nested.legal_actions().contains(&return_grain(4)));
    assert_eq!(
        nested
            .observe(0)
            .unwrap()
            .personal_return_domain
            .unwrap()
            .maximums
            .get(&Good::Grain),
        Some(&4)
    );
    let before = nested.clone();
    assert!(
        nested
            .apply("return-suspended-grain", return_grain(5))
            .is_err()
    );
    assert_eq!(nested, before);

    apply(&mut game, return_grain(4));
    drive(&mut game, |g| g.baking_observation().is_some());
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert_eq!(game.forced_baking_remaining(0), Some(1));
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::ClayOven,
            recipe_index: 0,
            units: 1,
        },
    );
    drive(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    apply(&mut game, Command::FinishBake { player: 0 });
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], 5);
}
#[test]
fn g_baking_field_feast_one_bake_oven_limit_then_required_fallback() {
    let mut game = fixture();
    activate(&mut game, CardId::WoodCutter);
    let cell = CellId::try_from(2).unwrap();
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell.into(),
                crop: Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    start_card(&mut game, CardId::HarvestFeast);
    drive(&mut game, |g| g.crop_withdrawal_observation().is_some());
    for index in 0..2 {
        let observation = game.crop_withdrawal_observation().unwrap();
        let source = observation.stacks[0].source;
        let amount = match source {
            CropStackRef::Card {
                card: CardId::BakingField,
                ..
            } => 3,
            CropStackRef::Farm { .. } => 1,
            _ => panic!("unexpected crop source: {source:?}"),
        };
        apply(
            &mut game,
            Command::ChooseCropWithdrawal {
                player: 0,
                source_card: CardId::HarvestFeast,
                source: Some(source),
                amount,
            },
        );
        if index == 0 {
            assert_eq!(game.state.players[0].inventory[&Good::Grain], 4);
            drive(&mut game, |g| g.crop_withdrawal_observation().is_some());
        }
    }
    drive(&mut game, |g| g.baking_observation().is_some());
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 8);
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(&event.result,
            Some(LifecycleResult::CropWithdrawalReceipt { player: 0, withdrawals, goods, .. })
            if withdrawals.len() == 2 && goods == &crate::goods(&[(Good::Grain, 4)]))
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(game.forced_baking_remaining(0), Some(3));
    assert!(game.state.players[0].card_crops.stacks().is_empty());
    let bake = game.baking_observation().unwrap().operation.unwrap();
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::ClayOven,
            recipe_index: 0,
            units: 1,
        },
    );
    drive(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    assert_eq!(
        game.recommend(),
        Some(Command::ConvertForcedGrain {
            player: 0,
            amount: 1
        })
    );
    let invalid = game.clone();
    assert!(
        game.apply(
            "fallback-too-much",
            Command::ConvertForcedGrain {
                player: 0,
                amount: 3
            }
        )
        .is_err()
    );
    assert_eq!(game, invalid);
    apply(
        &mut game,
        Command::ConvertForcedGrain {
            player: 0,
            amount: 2,
        },
    );
    drive(&mut game, |g| {
        g.baking_observation().is_some() && g.forced_baking_remaining(0) == Some(0)
    });
    let observation = game.baking_observation().unwrap();
    assert_eq!(observation.operation, Some(bake.clone()));
    assert_eq!(observation.baked_grain, 1);
    assert_eq!(
        observation.conversions[1].equipment,
        BakingEquipment::RawGrain
    );
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 5);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 7);
    apply(&mut game, Command::FinishBake { player: 0 });
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|e| e.operation.target == "crop-harvest")
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|e| e.operation.target == "bread-bake" && e.boundary == Some(Boundary::End))
            .count(),
        1
    );
}
fn ready(game: &Game) -> bool {
    game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
fn place(game: &mut Game, worker: usize, space: &str) {
    drive(game, ready);
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
}
fn choose(game: &mut Game, card: CardId) {
    let command = Command::ChooseCard {
        player: 0,
        card,
        cost: CostChoice::Resources,
    };
    drive(game, |g| g.legal_actions().contains(&command));
    apply(game, command);
    drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn g_baking_field_normal_hand_actual_prerequisites_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..20000)
        .find(|&seed| {
            let dealt = setup::deal_cards_from_pool(seed, &decks, None).unwrap();
            let hand = &dealt.hands[0];
            hand.contains(&CardId::BakingField)
                && hand.contains(&CardId::Academic)
                && shuffled_round_order(seed)[..2]
                    .iter()
                    .any(|space| space == "major_or_minor")
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 1, decks).unwrap();
    place(&mut game, 0, "p5_clay_3");
    drive(&mut game, ready);
    place(&mut game, 1, "occupation");
    choose(&mut game, CardId::Academic);
    drive(&mut game, |g| g.state.round == 2 && ready(g));
    place(&mut game, 0, "major_or_minor");
    choose(&mut game, CardId::Fireplace2);
    drive(&mut game, ready);
    let before = game.state.clone();
    place(&mut game, 1, "starting_player");
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::BakingField,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |g| g.legal_actions().contains(&command));
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let response = game.apply("normal-baking-field", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-baking-field", command.clone()).unwrap(),
        response
    );
    assert_eq!(
        saved.apply("normal-baking-field", command).unwrap(),
        response
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    assert!(
        game.state
            .card_table
            .rule_source(0, CardId::BakingField)
            .is_some()
    );
    let mut undo = game.clone();
    apply(&mut undo, Command::Undo { player: 0 });
    assert_eq!(undo.state, before);
    drive(&mut game, |g| {
        g.state.phase == Phase::Work && g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}
#[test]
fn g_baking_field_lost_equipment_unavoidable_food_is_not_baked_grain() {
    let mut game = fixture();
    activate(&mut game, CardId::Vegetarian);
    activate(&mut game, CardId::FoodCritic);
    activate(&mut game, CardId::Canoe);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::MadonnaStatue,
            &Inventory::new(),
            CostChoice::ReturnImprovements {
                cards: vec![CardId::ClayOven, CardId::Canoe],
            },
            game.card_play_conditions(0, None),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    start_card(&mut game, CardId::Almanac);
    drive(&mut game, |g| g.baking_observation().is_some());
    assert_eq!(
        game.recommend(),
        Some(Command::ConvertForcedGrain {
            player: 0,
            amount: 1
        })
    );
    apply(
        &mut game,
        Command::ConvertForcedGrain {
            player: 0,
            amount: 1,
        },
    );
    drive(&mut game, |g| {
        g.baking_observation().is_some() && g.forced_baking_remaining(0) == Some(0)
    });
    assert_eq!(game.baking_observation().unwrap().baked_grain, 0);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
    apply(&mut game, Command::FinishBake { player: 0 });
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 4);
    assert!(critic_markers(&game).is_empty());
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|e| e.boundary == Some(Boundary::End)
                && matches!(e.result, Some(LifecycleResult::Baking { grain: 0, .. })))
    );
}
#[test]
fn g_baking_field_harvest_helper_foreign_receipt_does_not_force_bake() {
    let mut game = fixture();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            1,
            CardId::HarvestHelper,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            4,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    drive(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::HarvestHelper)
        })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::HarvestHelper)
        .unwrap();
    let TimingEffect::HarvestOtherGrainField { fields } = &choice.effect else {
        panic!("helper fields")
    };
    assert_eq!(fields.len(), 1);
    let (owner, source) = fields[0];
    assert_eq!(owner, 0);
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key: choice.key,
            option: EffectOption::HarvestOtherGrainField {
                player: owner,
                source,
            },
        },
    );
    drive(&mut game, |g| {
        g.state.players[1].inventory.get(&Good::Grain) == Some(&1)
    });
    assert!(game.baking_observation().is_none());
    let receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find(|e| {
            e.actor == Some(1)
                && e.boundary.is_none()
                && matches!(
                    e.result,
                    Some(LifecycleResult::FieldReceipt {
                        source_player: 0,
                        ..
                    })
                )
        })
        .unwrap();
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|e| e.operation.target == "bread-bake"
                && e.operation.parent_event_id == Some(receipt.operation.event_id))
    );
    assert_eq!(
        game.state.players[0].card_crops.stacks()[&CardId::BakingField][&0].count,
        1
    );
}
