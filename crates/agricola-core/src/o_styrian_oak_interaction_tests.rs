//! Oak prices and purchases keep their source across real card and action bodies.
use super::*;
use crate::farm::FarmPlan;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("oak-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn next_command(game: &Game) -> Command {
    let legal = game.legal_actions();
    if let Some(timing) = game.timing_observation() {
        if let Some(choice) = timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
        {
            return legal
                .iter()
                .find(|command| {
                    matches!(command,
                    Command::ChooseEffectOption { key, .. } if *key == choice.key)
                })
                .cloned()
                .unwrap_or(Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                });
        }
        return Command::FinishTiming {
            player: timing.player,
        };
    }
    if let Some(housing) = game.housing_observation() {
        return Command::ChooseHousing {
            player: housing.player,
            plan: housing.recommended,
        };
    }
    if let Some(feeding) = game.feeding_observation() {
        return Command::Feed {
            player: feeding.player,
            food: feeding.required.min(feeding.available_food),
        };
    }
    if settled(game) && game.state.phase == Phase::Work {
        for space in [
            "p5_wood_4",
            "p5_clay_3",
            "reed_bank",
            "clay_pit",
            "fishing",
            "day_laborer",
            "grain_seeds",
            "p5_reed_stone_wood",
            "forest",
            "plow_field",
        ] {
            if let Some(command) = legal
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
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_000 {
        if stop(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!(
        "Oak interaction missed its boundary: round {}, phase {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let conditions = game.card_play_conditions(player, Some(0));
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            conditions,
            1,
        )
        .unwrap();
    farm_actions::pay_inventory(
        &mut game.state.players[player].inventory,
        &prepared.quote().pay,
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

fn place(game: &mut Game, player: usize, space: &str) {
    let worker = game.state.players[player]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    let command = Command::Place {
        player,
        worker,
        space: space.into(),
    };
    assert!(game.legal_actions().contains(&command));
    apply(game, command);
}

fn card_choice(game: &Game, player: usize, card: CardId) -> Option<Command> {
    game.legal_actions().into_iter().find(|command| {
        matches!(command, Command::ChooseCard { player: owner, card: selected, .. }
            if *owner == player && *selected == card)
    })
}

fn fixture(own: &[CardId], own_hand: &[CardId], other: &[CardId], other_hand: &[CardId]) -> Game {
    let mut game = Game::new(105_024, 0).unwrap();
    drive(&mut game, settled);
    game.state.card_table = CardTable::new(std::array::from_fn(|player| match player {
        0 => [CardId::Academic, CardId::StyrianOak]
            .into_iter()
            .chain(own.iter().copied())
            .chain(own_hand.iter().copied())
            .filter(|card| cards::metadata(*card).kind != cards::CardKind::MajorImprovement)
            .collect(),
        1 => other
            .iter()
            .chain(other_hand)
            .copied()
            .filter(|card| cards::metadata(*card).kind != cards::CardKind::MajorImprovement)
            .collect(),
        _ => vec![],
    }))
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 40),
            (Good::Wood, 20),
            (Good::Clay, 10),
            (Good::Stone, 10),
            (Good::Reed, 8),
        ]);
    }
    activate(&mut game, 0, CardId::Academic);
    for &card in own {
        activate(&mut game, 0, card);
    }
    for &card in other {
        activate(&mut game, 1, card);
    }
    place(&mut game, 0, "starting_player");
    drive(&mut game, |game| {
        card_choice(game, 0, CardId::StyrianOak).is_some()
    });
    let command = card_choice(&game, 0, CardId::StyrianOak).unwrap();
    apply(&mut game, command);
    drive(&mut game, settled);
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::CardBody
            && event.actor == 0
            && event
                .card
                .as_ref()
                .and_then(|card| card.result.as_ref())
                .is_some_and(|result| result.card == CardId::StyrianOak)
    }));
    assert_eq!(price(&game), 5);
    game
}

fn activation(game: &Game, card: CardId) -> u64 {
    game.state.card_table.activation(card).unwrap().event_id
}

fn price(game: &Game) -> u8 {
    game.price_marker_facts(
        0,
        CardId::StyrianOak,
        Some(activation(game, CardId::StyrianOak)),
    )
    .unwrap()
    .remaining
}

fn purchase(game: &Game) -> Command {
    let active = activation(game, CardId::StyrianOak);
    let command = Command::ChooseEffect {
        player: 0,
        key: BoundaryKey::Ability {
            instance_id: active,
            ability_index: 1,
        },
    };
    assert!(game.legal_actions().contains(&command));
    command
}

fn effect_key(game: &Game, card: CardId) -> Option<BoundaryKey> {
    game.timing_observation().and_then(|timing| {
        timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .map(|choice| choice.key)
    })
}

fn add_room(game: &mut Game, player: usize) {
    let cell = game.state.players[player].farm.legal_room_cells()[0];
    let (farm, cost) = game.state.players[player]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[player].inventory, &cost).unwrap();
    game.state.players[player].farm = farm;
}

#[test]
fn o_oak_interaction_supply_wood_triggers_seller_but_not_action_takers_or_buyer() {
    let mut game = fixture(
        &[
            CardId::ResourceSeller,
            CardId::Woodcutter,
            CardId::BerryPicker,
        ],
        &[],
        &[CardId::WoodBuyer],
        &[],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 5)]);
    let buyer_inventory = game.state.players[1].inventory.clone();
    let seller_source = activation(&game, CardId::ResourceSeller);
    let oak_source = activation(&game, CardId::StyrianOak);
    let trace_start = game.state.lifecycle_trace.len();
    let command = purchase(&game);
    apply(&mut game, command);
    drive(&mut game, |game| {
        effect_key(game, CardId::ResourceSeller).is_some()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&6));
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: oak_source
        }),
        1
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: seller_source
        }),
        0
    );
    let receipt = game.state.lifecycle_trace[trace_start..].iter().find(|event| {
        event.boundary == Some(Boundary::After)
            && matches!(&event.result,
                Some(LifecycleResult::AbilityReceipt { source, from: GoodsSource::GeneralStock, goods: received, .. })
                    if source.card() == CardId::StyrianOak && received == &goods(&[(Good::Wood, 6)]))
    }).expect("Oak's actual supply receipt exposes the normal After boundary");
    let seller_key = effect_key(&game, CardId::ResourceSeller).unwrap();
    assert_eq!(
        game.timing_observation().unwrap().operation,
        receipt.operation
    );
    let select = Command::ChooseEffectOption {
        player: 0,
        key: seller_key,
        option: EffectOption::Receive {
            goods: goods(&[(Good::Wood, 1)]),
        },
    };
    assert!(game.legal_actions().contains(&select));
    let accepted = game.apply("oak-seller-receipt", select.clone()).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(
        restored.apply("oak-seller-receipt", select).unwrap(),
        accepted
    );
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(game == restored, "saved receipt reaction must commit once");
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 7)]));
    assert_eq!(game.state.players[1].inventory, buyer_inventory);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: seller_source
        }),
        1
    );
    assert!(
        !game.state.lifecycle_trace[trace_start..]
            .iter()
            .any(|event| {
                matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. })
            if [CardId::Woodcutter, CardId::BerryPicker, CardId::WoodBuyer].contains(&source.card()))
            })
    );
}

#[test]
fn o_oak_interaction_madonna_return_removes_the_price_and_undo_restores_the_live_offer() {
    let mut game = fixture(&[CardId::Spices], &[CardId::MadonnaStatue], &[], &[]);
    drive(&mut game, |game| {
        game.state.round == 2 && game.state.phase == Phase::Work && settled(game)
    });
    assert_eq!(price(&game), 4);
    assert_eq!(game.state.current_player, Some(0));
    let oak_source = activation(&game, CardId::StyrianOak);
    let old_offer = purchase(&game);
    let checkpoint = game.state.clone();
    let inventory = game.state.players[0].inventory.clone();
    place(&mut game, 0, "starting_player");
    let choice = Command::ChooseCard {
        player: 0,
        card: CardId::MadonnaStatue,
        cost: CostChoice::ReturnImprovements {
            cards: vec![CardId::Spices, CardId::StyrianOak],
        },
    };
    drive(&mut game, |game| game.legal_actions().contains(&choice));
    let accepted = game.apply("oak-madonna-return", choice.clone()).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(
        restored.apply("oak-madonna-return", choice).unwrap(),
        accepted
    );
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(
        game == restored,
        "saved Madonna return must preserve marker ownership"
    );
    assert!(
        game.state
            .card_table
            .activation(CardId::StyrianOak)
            .is_none()
    );
    assert!(game.card_observation(0).price_markers.is_empty());
    assert!(
        game.price_marker_facts(0, CardId::StyrianOak, Some(oak_source))
            .is_none()
    );
    assert_eq!(game.state.players[0].inventory, inventory);
    let before_rejected = game.clone();
    assert!(game.apply("oak-returned-offer", old_offer.clone()).is_err());
    assert!(
        game == before_rejected,
        "returned-source choice cannot change the state"
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == checkpoint,
        "Undo must restore the original marker source"
    );
    assert_eq!(price(&restored), 4);
    assert_eq!(
        restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: oak_source
        }),
        0
    );
    assert!(restored.legal_actions().contains(&old_offer));
    apply(&mut restored, old_offer);
    drive(&mut restored, settled);
    assert_eq!(
        restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: oak_source
        }),
        1
    );
    assert_eq!(
        restored.state.players[0].inventory.get(&Good::Food),
        Some(&(inventory[&Good::Food] - 4))
    );
    assert_eq!(
        restored.state.players[0].inventory.get(&Good::Wood),
        Some(&(inventory[&Good::Wood] + 6))
    );
}

#[test]
fn o_oak_interaction_foreign_education_grant_resumes_after_purchase_and_independent_undo() {
    let mut game = fixture(
        &[],
        &[],
        &[CardId::Woodcutter, CardId::CompulsoryEducation],
        &[CardId::SeedSeller],
    );
    add_room(&mut game, 1);
    game.state.players[0].inventory = goods(&[(Good::Food, 5)]);
    game.state.round = 14;
    set_current_round_space_for_test(&mut game, "family_growth_then_minor");
    place(&mut game, 1, "family_growth_then_minor");
    drive(&mut game, |game| {
        effect_key(game, CardId::CompulsoryEducation).is_some()
    });
    let education = effect_key(&game, CardId::CompulsoryEducation).unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 1,
            key: education,
        },
    );
    drive(&mut game, |game| {
        card_choice(game, 1, CardId::SeedSeller).is_some()
    });
    let granted = card_choice(&game, 1, CardId::SeedSeller).unwrap();
    let checkpoint = game.state.clone();
    let oak_source = activation(&game, CardId::StyrianOak);
    let command = purchase(&game);
    let accepted = game
        .apply("oak-inside-foreign-grant", command.clone())
        .unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(
        restored.apply("oak-inside-foreign-grant", command).unwrap(),
        accepted
    );
    drive(&mut game, |game| game.legal_actions().contains(&granted));
    drive(&mut restored, |game| {
        game.legal_actions().contains(&granted)
    });
    assert!(
        game == restored,
        "foreign occupation continuation survives a saved purchase"
    );
    assert_eq!(game.state.players[1].workers.len(), 3);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: oak_source
        }),
        1
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 6)]));
    assert_eq!(game.undo.as_ref().unwrap().actor, 0);
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == checkpoint,
        "Oak Undo must retain the birth and education choice"
    );
    assert_eq!(
        restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: oak_source
        }),
        0
    );
    assert!(restored.legal_actions().contains(&granted));
    apply(&mut game, granted);
    drive(&mut game, settled);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::SeedSeller)
    );
    assert_eq!(game.state.players[1].inventory.get(&Good::Grain), Some(&1));
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 6)]));
}

#[test]
fn o_oak_interaction_final_round_free_purchase_waits_for_ski_fee_and_cooking_children() {
    let mut game = fixture(&[CardId::Fireplace2], &[], &[CardId::SkiInstructor], &[]);
    for round in 2..=6 {
        game.state.round = round;
        let operation = game.operation("round-start-phase", None).unwrap();
        Game::queue_operation(
            &mut game.state.lifecycle,
            game.state.phase,
            round,
            &operation,
            Some(0),
            rounds::LifecycleEffect::None,
        );
        drive(&mut game, settled);
    }
    assert_eq!(price(&game), 0);
    add_room(&mut game, 0);
    game.state.players[0].inventory = goods(&[(Good::Sheep, 1)]);
    game.state.round = 14;
    game.state.current_player = Some(0);
    set_current_round_space_for_test(&mut game, "family_growth_then_minor");
    let free_offer = purchase(&game);
    let oak_source = activation(&game, CardId::StyrianOak);
    place(&mut game, 0, "family_growth_then_minor");
    drive(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::CollectGrowthFood { .. }
            )
        })
    });
    assert_eq!(game.growth_food_funding_player(), Some(0));
    assert!(!game.legal_actions().contains(&free_offer));
    let before_rejected = game.clone();
    assert!(
        game.apply("oak-cannot-interrupt-accepted-fee", free_offer.clone())
            .is_err()
    );
    assert!(
        game == before_rejected,
        "unrelated purchase cannot escape the fee barrier"
    );
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit == goods(&[(Good::Sheep, 1)]))
        .unwrap();
    let cook = Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index,
        units: 1,
    };
    assert!(game.legal_actions().contains(&cook));
    apply(&mut game, cook);
    let mut checked_children = false;
    for _ in 0..300 {
        if settled(&game) {
            break;
        }
        if !game.state.lifecycle_trace.iter().any(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(LifecycleResult::GrowthFoodTransfer { .. })
                )
        }) {
            checked_children = true;
            assert!(!game.legal_actions().contains(&free_offer));
            assert!(game.during_ability_sources().is_empty());
            assert_eq!(
                game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                    activation_event_id: oak_source
                }),
                0
            );
        }
        let command = next_command(&game);
        apply(&mut game, command);
    }
    assert!(settled(&game));
    assert!(checked_children);
    assert_eq!(game.state.players[0].begging, 0);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert!(game.legal_actions().contains(&free_offer));
    apply(&mut game, free_offer);
    drive(&mut game, settled);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: oak_source
        }),
        1
    );
    assert_eq!(price(&game), 0);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 1), (Good::Wood, 6)])
    );
}
