use super::*;
#[test]
fn g_crop_transfer_cards_printed_contracts() {
    for id in [108080, 108115] {
        let card = cards::card(CardId::try_from(id).unwrap()).expect("crop transfer card executes");
        assert_eq!(
            card.cost,
            cards::CardCost::Resources {
                goods: Inventory::new()
            }
        );
        assert_eq!(card.play_disposition, cards::PlayDisposition::Keep);
    }
}
use farm::{CellId, Crop, Farm, FarmPlan, Planting};
fn cell(id: u8) -> CellId {
    CellId::try_from(id).unwrap()
}
fn planted() -> Farm {
    Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: cell(2).into(),
                    crop: Crop::Grain,
                },
                Planting {
                    site: cell(3).into(),
                    crop: Crop::Vegetable,
                },
            ],
        })
        .unwrap()
        .0
}
fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("crop-transfer-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..320 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let next=actions.iter().find(|command|matches!(command,Command::FinishTiming{..}|Command::FinishAction{..})).cloned().or_else(||actions.iter().find(|command|matches!(command,Command::Place{space,..} if ["clay_pit","traveling_players","day_laborer","reed_bank","p5_reed_stone_wood","p5_wood_4","p5_animals","p5_build_room_or_traveling_players"].contains(&space.as_str()))).cloned()).or_else(||game.recommend()).expect("crop transfer progresses");
        apply(game, next);
    }
    panic!("crop transfer boundary did not appear");
}
fn ready(game: &Game, player: usize) -> bool {
    game.state.current_player == Some(player)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
fn activate(game: &mut Game, owner: usize, card: CardId) {
    let cost = match cards::card(card).unwrap().cost {
        cards::CardCost::ResourceAlternatives { options } => CostChoice::ResourceAlternative {
            goods: options[0].clone(),
        },
        _ => CostChoice::Resources,
    };
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            owner,
            card,
            &goods(&[
                (Good::Food, 100),
                (Good::Wood, 100),
                (Good::Clay, 100),
                (Good::Reed, 100),
                (Good::Stone, 100),
            ]),
            cost,
            game.card_play_conditions(owner, Some(0)),
            game.state.round,
        )
        .unwrap_or_else(|error| panic!("activate {card:?}: {error}"));
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(owner);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap_or_else(|error| panic!("commit {card:?}: {error}"));
}
fn fixture(cards: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.players[0].farm = planted();
    game.state.card_table =
        CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
    game
}
fn sow_card(game: &mut Game, card: CardId, slot: u8, crop: Crop) {
    let source = game.state.card_table.rule_source(0, card).unwrap();
    game.state.players[0]
        .card_crops
        .sow(source, slot, crop, 0)
        .unwrap();
}
fn start_card(game: &mut Game, worker: usize, card: CardId) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: "starting_player".into(),
        },
    );
    let choose = Command::ChooseCard {
        player: 0,
        card,
        cost: CostChoice::Resources,
    };
    drive(game, |game| game.legal_actions().contains(&choose));
    apply(game, choose);
}
fn take_current(game: &mut Game, amount: u32) {
    let choice = game.crop_withdrawal_observation().unwrap();
    let source = if amount == 0 {
        None
    } else {
        Some(choice.stacks[0].source)
    };
    apply(
        game,
        Command::ChooseCropWithdrawal {
            player: choice.player,
            source_card: choice.cause.card(),
            source,
            amount,
        },
    );
}
#[test]
fn edible_roots_rewards_each_depleted_site_in_one_non_harvest_receipt() {
    let mut game = fixture(&[
        CardId::EdibleRoots,
        CardId::HarvestFeast,
        CardId::Acreage,
        CardId::Woodcutter,
        CardId::Forester,
        CardId::Patron,
    ]);
    for card in [
        CardId::Woodcutter,
        CardId::Forester,
        CardId::Patron,
        CardId::Acreage,
        CardId::EdibleRoots,
    ] {
        activate(&mut game, 0, card);
    }
    sow_card(&mut game, CardId::Acreage, 0, Crop::Grain);
    sow_card(&mut game, CardId::Acreage, 1, Crop::Grain);

    start_card(&mut game, 0, CardId::HarvestFeast);
    let initial_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    for _ in 0..4 {
        drive(&mut game, |game| {
            game.crop_withdrawal_observation().is_some()
        });
        let choice = game.crop_withdrawal_observation().unwrap();
        let stack = &choice.stacks[0];
        let amount = match game.crop_site(0, stack.source) {
            Some(SowSite::FarmCell { cell: site }) if site == cell(2) => stack.maximum,
            Some(SowSite::Card {
                card: CardId::Acreage,
                slot: 0,
            }) => stack.maximum,
            _ => 1,
        };
        take_current(&mut game, amount);
    }
    drive(&mut game, |game| ready(game, 1));
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        initial_food + 2
    );
    assert_eq!(
        game.state.players[0].card_crops.stacks()[&CardId::Acreage][&1].count,
        2
    );
    assert!(game.state.players[0].farm.field_stacks(cell(2)).is_empty());
    assert_eq!(game.state.players[0].farm.field_stacks(cell(3))[0].count, 1);
}

#[test]
fn g_crop_transfer_feast_conserves_card_and_physical_resources_for_all_players_without_harvest() {
    let mut game = fixture(&[
        CardId::HarvestFeast,
        CardId::Academic,
        CardId::WoodCutter,
        CardId::Tutor,
        CardId::Acreage,
        CardId::Forester,
    ]);
    for card in [
        CardId::Academic,
        CardId::WoodCutter,
        CardId::Tutor,
        CardId::Acreage,
        CardId::Forester,
    ] {
        activate(&mut game, 0, card);
    }
    sow_card(&mut game, CardId::Acreage, 0, Crop::Grain);
    sow_card(&mut game, CardId::Forester, 0, Crop::Wood);
    game.state.players[1].farm = planted();
    let before0 = game.state.players[0].farm.crops();
    let start = game.state.lifecycle_trace.len();
    start_card(&mut game, 0, CardId::HarvestFeast);
    drive(&mut game, |game| {
        game.crop_withdrawal_observation().is_some()
    });
    let choice = game.crop_withdrawal_observation().unwrap();
    let mut invalid = Command::ChooseCropWithdrawal {
        player: 0,
        source_card: CardId::HarvestFeast,
        source: Some(choice.stacks[0].source),
        amount: 4,
    };
    let before = game.clone();
    assert!(game.apply("too-much-crop", invalid.clone()).is_err());
    assert_eq!(game, before);
    invalid = Command::ChooseCropWithdrawal {
        player: 1,
        source_card: CardId::HarvestFeast,
        source: Some(choice.stacks[0].source),
        amount: 1,
    };
    assert!(game.apply("wrong-owner", invalid).is_err());
    assert_eq!(game, before);
    let inventory_before = game.state.players[0].inventory.clone();
    let card_crops_before = game.state.players[0].card_crops.clone();
    for (index, amount) in [2, 1, 3, 2, 2, 0].into_iter().enumerate() {
        take_current(&mut game, amount);
        if index < 3 {
            assert_eq!(game.state.players[0].inventory, inventory_before);
            assert_eq!(game.state.players[0].farm.crops(), before0);
            assert_eq!(game.state.players[0].card_crops, card_crops_before);
        }
        drive(&mut game, |game| {
            game.crop_withdrawal_observation().is_some()
                || (game.state.pending.is_none() && game.state.lifecycle.is_empty())
        });
    }
    assert_eq!(
        game.state.players[0].farm.crops(),
        goods(&[(Good::Grain, 1), (Good::Vegetable, 1)])
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&5));
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    assert_eq!(game.state.players[1].inventory.get(&Good::Grain), Some(&2));
    assert_eq!(before0, goods(&[(Good::Grain, 3), (Good::Vegetable, 2)]));
    let events = &game.state.lifecycle_trace[start..];
    assert!(
        !events
            .iter()
            .any(|event| event.operation.target == "crop-harvest"
                || matches!(event.result, Some(LifecycleResult::CropHarvest { .. })))
    );
    let bodies: Vec<_> = events
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::CropWithdrawal { .. }))
        })
        .collect();
    assert_eq!(bodies.len(), 2);
    for receipt in events.iter().filter(|event| {
        event.boundary.is_none()
            && matches!(
                event.result,
                Some(LifecycleResult::CropWithdrawalReceipt { .. })
            )
    }) {
        assert!(
            bodies
                .iter()
                .any(|body| Some(body.operation.event_id) == receipt.operation.parent_event_id)
        );
    }
}
fn fish_fixture() -> Game {
    let mut game = fixture(&[
        CardId::FishFarm,
        CardId::Academic,
        CardId::WoodCutter,
        CardId::Gardener,
        CardId::CornStorehouse,
        CardId::Acreage,
        CardId::Forester,
        CardId::Sower,
        CardId::MarketWoman,
    ]);
    for card in [
        CardId::Academic,
        CardId::WoodCutter,
        CardId::Gardener,
        CardId::CornStorehouse,
        CardId::Acreage,
        CardId::Forester,
        CardId::Sower,
        CardId::MarketWoman,
        CardId::FishFarm,
    ] {
        activate(&mut game, 0, card);
    }
    sow_card(&mut game, CardId::Acreage, 0, Crop::Grain);
    sow_card(&mut game, CardId::Acreage, 1, Crop::Grain);
    sow_card(&mut game, CardId::Forester, 0, Crop::Wood);
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3), cell(4), cell(7), cell(8)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::SowWithScarecrow {
            plantings: vec![
                Planting {
                    site: cell(2).into(),
                    crop: Crop::Grain,
                },
                Planting {
                    site: cell(3).into(),
                    crop: Crop::Vegetable,
                },
                Planting {
                    site: cell(4).into(),
                    crop: Crop::Vegetable,
                },
            ],
            cell: cell(2),
            smallholder: false,
        })
        .unwrap()
        .0;
    game
}
fn other_fishing(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    drive(game, |game| ready(game, 1));
    apply(
        game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "fishing".into(),
        },
    );
    drive(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::FishFarm)
        })
    });
}
#[test]
fn g_crop_transfer_fish_farm_is_optional_one_per_site_excludes_wood_and_keeps_receipt_reactions() {
    let mut game = fish_fixture();
    other_fishing(&mut game);
    let start = game.state.lifecycle_trace.len();
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::FishFarm)
        .unwrap()
        .key;
    let mut declined = game.clone();
    apply(&mut declined, Command::FinishTiming { player: 0 });
    drive(&mut declined, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(
        !declined.state.players[0]
            .inventory
            .contains_key(&Good::Grain)
    );
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let first = game.crop_withdrawal_observation().unwrap();
    assert_eq!(first.stacks.len(), 2);
    assert!(!first.may_decline);
    let before = game.clone();
    assert!(
        game.apply(
            "fish-double",
            Command::ChooseCropWithdrawal {
                player: 0,
                source_card: CardId::FishFarm,
                source: Some(first.stacks[0].source),
                amount: 2
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let initial_farm = game.state.players[0].farm.clone();
    let initial_cards = game.state.players[0].card_crops.clone();
    let initial_stock = game.state.players[0].inventory.clone();
    take_current(&mut game, 1);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for _ in 1..5 {
        assert_eq!(game.state.players[0].farm, initial_farm);
        assert_eq!(game.state.players[0].card_crops, initial_cards);
        assert_eq!(game.state.players[0].inventory, initial_stock);
        drive(&mut game, |game| {
            game.crop_withdrawal_observation().is_some()
        });
        drive(&mut restored, |game| {
            game.crop_withdrawal_observation().is_some()
        });
        assert_eq!(
            game.crop_withdrawal_observation(),
            restored.crop_withdrawal_observation()
        );
        take_current(&mut game, 1);
        take_current(&mut restored, 1);
    }
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Sower)
        })
    });
    drive(&mut restored, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Sower)
        })
    });
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&2)
    );
    let timing = game.timing_observation().unwrap();
    let sower = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Sower)
        .unwrap();
    assert_eq!(
        sower.effect,
        rule_actions::TimingEffect::GrantAction {
            action: cards::GrantedAction::Sow {
                maximum_plantings: Some(2),
                crop: Some(Crop::Vegetable),
            },
        }
    );
    assert!(
        timing
            .choices
            .iter()
            .all(|choice| choice.source_card != CardId::Gardener)
    );
    let market_key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::MarketWoman)
        .map(|choice| choice.key);
    if let Some(key) = market_key {
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        drive(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Sower)
            })
        });
    }
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Sower)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let sow = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        player: 0,
        plan: FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: cell(7).into(),
                    crop: Crop::Vegetable,
                },
                Planting {
                    site: cell(8).into(),
                    crop: Crop::Vegetable,
                },
            ],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
    };
    drive(&mut game, |game| game.legal_actions().contains(&sow));
    apply(&mut game, sow);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&5));
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Vegetable)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Vegetable),
        Some(&6)
    );
    assert_eq!(
        game.state.players[0].card_crops.goods().get(&Good::Wood),
        Some(&3)
    );
    assert!(
        !game.state.lifecycle_trace[start..]
            .iter()
            .any(|event| event.operation.target == "crop-harvest")
    );
    assert_eq!(
        game.state.lifecycle_trace[start..]
            .iter()
            .filter(|event| event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::CropWithdrawal { .. })))
            .count(),
        1
    );
    assert_eq!(game.state.lifecycle_trace[start..].iter().filter(|event|
        event.boundary.is_none() && matches!(&event.result,
            Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::MarketWoman)
    ).count(), 1);
}
#[test]
fn g_crop_transfer_lost_activation_rejects_actual_withdrawal_and_receipt() {
    let mut game = fish_fixture();
    other_fishing(&mut game);
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::FishFarm)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    for index in 0..5 {
        take_current(&mut game, 1);
        if index < 4 {
            drive(&mut game, |game| {
                game.crop_withdrawal_observation().is_some()
            });
        }
    }
    drive(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(step.effect, rounds::LifecycleEffect::WithdrawCrop { .. })
                && step.event.boundary.is_none()
        })
    });
    let mut lost = game.clone();
    lost.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = lost.clone();
    assert!(lost.apply("lost-withdrawal", Command::Advance).is_err());
    assert_eq!(lost, before);
    drive(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::ReceiveWithdrawnCrop { .. }
            ) && step.event.boundary.is_none()
        })
    });
    let mut lost = game.clone();
    lost.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = lost.clone();
    assert!(
        lost.apply("lost-withdrawal-receipt", Command::Advance)
            .is_err()
    );
    assert_eq!(lost, before);
}
fn normal_setup(card: CardId, second_occupation: bool) -> Game {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..10000)
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0];
            hand.contains(&card)
                && hand.contains(&CardId::Academic)
                && (!second_occupation
                    || hand.iter().any(|&card| {
                        card != CardId::Academic
                            && cards::card(card).is_ok_and(|definition| {
                                definition.kind == cards::CardKind::Occupation
                                    && definition.additional_play_cost.is_empty()
                                    && cards::on_play(card, 2)
                                        .is_ok_and(|effects| effects.is_empty())
                            })
                    }))
                && shuffled_round_order(seed)[..2]
                    .iter()
                    .any(|space| space == "sow_and_bake")
        })
        .unwrap();
    Game::with_decks(seed, 1, decks).unwrap()
}
fn place(game: &mut Game, worker: usize, space: &str) {
    drive(game, |game| ready(game, 0));
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
}
fn choose_card(game: &mut Game, card: CardId) {
    let command = Command::ChooseCard {
        player: 0,
        card,
        cost: CostChoice::Resources,
    };
    drive(game, |game| game.legal_actions().contains(&command));
    apply(game, command);
    drive(game, |game| {
        ready(game, 0) || game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}
fn normal_crops(game: &mut Game, feast: bool) {
    place(game, 0, "occupation");
    choose_card(game, CardId::Academic);
    place(game, 1, "grain_seeds");
    drive(game, |game| game.state.round == 2 && ready(game, 0));
    place(game, 0, "plow_field");
    let plow = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        player: 0,
        plan: FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
    };
    drive(game, |game| game.legal_actions().contains(&plow));
    apply(game, plow);
    drive(game, |game| ready(game, 0));
    if feast {
        place(game, 1, "occupation");
        drive(game, |game| {
            game.legal_actions()
                .iter()
                .any(|command| matches!(command, Command::ChooseCard { .. }))
        });
        let command=game.legal_actions().into_iter().find(|command|matches!(command,Command::ChooseCard{card,cost:CostChoice::Resources,..} if *card!=CardId::Academic&&cards::card(*card).is_ok_and(|definition|definition.kind==cards::CardKind::Occupation&&definition.additional_play_cost.is_empty()&&cards::on_play(*card,2).is_ok_and(|effects|effects.is_empty())))).unwrap();
        apply(game, command);
        drive(game, |game| game.state.round == 3 && ready(game, 0));
        place(game, 0, "sow_and_bake");
    } else {
        place(game, 1, "sow_and_bake");
    }
    let sow = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        player: 0,
        plan: FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell(2).into(),
                crop: Crop::Grain,
            }],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
    };
    drive(game, |game| game.legal_actions().contains(&sow));
    apply(game, sow);
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    if !feast {
        drive(game, |game| game.state.round == 3 && ready(game, 0));
    }
}
fn assert_saved_retry(game: &mut Game, command: Command, undo_before: Option<&State>) {
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&*game).unwrap()).unwrap();
    let response = game
        .apply("normal-crop-withdrawal", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-crop-withdrawal", command.clone())
            .unwrap(),
        response
    );
    assert_eq!(game, &once);
    assert_eq!(
        saved.apply("normal-crop-withdrawal", command).unwrap(),
        response
    );
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    if let Some(before) = undo_before {
        let mut undo = game.clone();
        apply(&mut undo, Command::Undo { player: 0 });
        assert!(
            undo.state == *before,
            "Undo restores the source play before automatic round transition"
        );
    }
    drive(game, |game| {
        game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
    });
    drive(&mut saved, |game| {
        game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
    });
    assert_eq!(game, &saved);
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "public replay reaches the same settled decision"
    );
}
#[test]
fn g_crop_transfer_feast_normal_hand_quantity_save_retry_undo_and_public_record() {
    let mut game = normal_setup(CardId::HarvestFeast, true);
    normal_crops(&mut game, true);
    drive(&mut game, |game| ready(game, 0));
    let before = game.state.clone();
    start_card(&mut game, 1, CardId::HarvestFeast);
    drive(&mut game, |game| {
        game.crop_withdrawal_observation().is_some()
    });
    let choice = game.crop_withdrawal_observation().unwrap();
    assert_saved_retry(
        &mut game,
        Command::ChooseCropWithdrawal {
            player: 0,
            source_card: CardId::HarvestFeast,
            source: Some(choice.stacks[0].source),
            amount: 2,
        },
        Some(&before),
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&2));
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&1)
    );
}
#[test]
fn g_crop_transfer_fish_normal_hand_fishing_save_retry_undo_and_public_record() {
    let mut game = normal_setup(CardId::FishFarm, false);
    normal_crops(&mut game, false);
    start_card(&mut game, 0, CardId::FishFarm);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    drive(&mut game, |game| ready(game, 1));
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 1,
            space: "fishing".into(),
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::FishFarm)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::FishFarm)
        .unwrap()
        .key;
    let mut undo = game.clone();
    apply(&mut undo, Command::FinishTiming { player: 0 });
    drive(&mut undo, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(!undo.state.players[0].inventory.contains_key(&Good::Grain)); // accepted foreign decisions correctly close the visiting player's Undo
    assert!(
        undo.apply("foreign-fish-undo", Command::Undo { player: 1 })
            .is_err()
    );
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let choice = game.crop_withdrawal_observation().unwrap();
    assert_saved_retry(
        &mut game,
        Command::ChooseCropWithdrawal {
            player: 0,
            source_card: CardId::FishFarm,
            source: Some(choice.stacks[0].source),
            amount: 1,
        },
        None,
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&2)
    );
    assert_ne!(game.state, before);
}
