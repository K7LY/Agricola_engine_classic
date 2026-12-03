use super::*;
#[test]
fn k_wood_carver_printed_identity() {
    let card = cards::card(CardId::WoodCarver).expect("classic K301 executes");
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(card.printed_points, 0);
}
use crate::farm::{CellId, FarmPlan, HouseMaterial};
use crate::wood_carver::FarmDiscount;
fn fixture(extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut ids = vec![CardId::WoodCarver];
    ids.extend(extra);
    game.state.card_table = CardTable::new([ids.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for id in ids
        .into_iter()
        .filter(|id| cards::metadata(*id).kind == cards::CardKind::Occupation)
    {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                id,
                &goods(&[(Good::Wood, 100), (Good::Clay, 100), (Good::Food, 100)]),
                cards::CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory =
        goods(&[(Good::Wood, 20), (Good::Reed, 20), (Good::Food, 20)]);
    game
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("carver-{}", game.ledger.len()), command)
        .unwrap();
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..150 {
        if stop(game) {
            return;
        }
        let action = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::FinishTiming { .. }))
            .or_else(|| game.recommend())
            .unwrap();
        apply(game, action);
    }
    panic!("Wood Carver boundary not reached");
}
#[test]
fn k_wood_carver_optional_improvement_quote_and_real_round_scope() {
    let mut game = fixture(&[]);
    let ordinary = game.state.card_table.prepare_play(
        0,
        CardId::Joinery,
        &goods(&[(Good::Wood, 1), (Good::Stone, 2)]),
        cards::CostChoice::Resources,
        None,
        1,
    );
    assert!(ordinary.is_err());
    let discount = cards::CostChoice::WoodCarver {
        base: Box::new(cards::CostChoice::Resources),
    };
    let quote = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Joinery,
            &goods(&[(Good::Wood, 1), (Good::Stone, 2)]),
            discount.clone(),
            None,
            1,
        )
        .unwrap();
    assert_eq!(
        quote.quote().pay,
        goods(&[(Good::Wood, 1), (Good::Stone, 2)])
    );
    assert!(
        game.state
            .card_table
            .prepare_play(
                0,
                CardId::Fireplace2,
                &goods(&[(Good::Clay, 2)]),
                discount.clone(),
                None,
                1
            )
            .is_err()
    );
    let event = game.wood_carver_available(0).unwrap();
    assert!(game.validate_wood_carver_choice(0, &discount).is_ok());
    game.record_source_use(event.use_key(), Some(31)).unwrap();
    assert!(game.validate_wood_carver_choice(0, &discount).is_err());
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(restored.wood_carver_available(0).is_none());
    game.state.round += 1;
    assert_eq!(game.wood_carver_available(0), Some(event));
}
#[test]
fn k_wood_carver_discounted_build_candidates_and_original_material() {
    let mut game = fixture(&[CardId::FrameBuilder, CardId::AlternativeDesigner]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 4), (Good::Reed, 2)]);
    assert!(game.has_farm_action(0, "build_rooms_or_stables"));
    let choices = game.farm_choices(0, "build_rooms_or_stables");
    assert!(choices.iter().any(|c| matches!((&c.plan,c.wood_carver),
        (FarmPlan::Build { rooms, stables }, Some(FarmDiscount::Room { .. })) if rooms.len()==1&&stables.is_empty())));
    game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
    assert!(
        game.farm_choices(0, "build_rooms_or_stables")
            .iter()
            .any(|c| c.wood_carver == Some(FarmDiscount::Stables {}))
    );
    let room = FarmPlan::Build {
        rooms: vec![CellId::new(2, 0).unwrap()],
        stables: vec![],
    };
    assert!(
        !FarmDiscount::Room {
            cell: CellId::new(2, 0).unwrap()
        }
        .matches(&room, HouseMaterial::Clay)
    );
    assert!(
        !FarmDiscount::Room {
            cell: CellId::new(2, 0).unwrap()
        }
        .matches(&room, HouseMaterial::Stone)
    );
    game.state.players[0].inventory = goods(&[(Good::Wood, 3)]);
    assert!(
        game.farm_choices(0, "fences")
            .iter()
            .any(|c| c.wood_carver == Some(FarmDiscount::Fences {}))
    );
    game.state.players[0].inventory = goods(&[(Good::Clay, 1)]);
    assert!(game.farm_choices(0, "build_rooms_or_stables").iter().any(|choice| {
        matches!(&choice.plan, FarmPlan::Build { rooms, stables } if rooms.is_empty() && stables.len() == 1)
            && choice.wood_carver == Some(FarmDiscount::Stables {})
            && choice.wood_substitution == Some(cards::WoodReplacement { clay: 1, stone: 0 })
    }));
}
#[test]
fn k_wood_carver_actual_stable_success_save_retry_undo_and_shared_cost() {
    let mut game = fixture(&[]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::ChooseFarm {
                    wood_carver: Some(FarmDiscount::Stables {}),
                    wood_substitution: None,
                    ..
                }
            )
        })
        .unwrap();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let outcome = game.apply("discounted-stable", command.clone()).unwrap();
    assert_eq!(
        game.apply("discounted-stable", command.clone()).unwrap(),
        outcome
    );
    assert_eq!(saved.apply("discounted-stable", command).unwrap(), outcome);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert!(game.wood_carver_available(0).is_none());
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert!(game.wood_carver_available(0).is_some());
}
#[test]
fn k_wood_carver_semantic_record_preserves_selected_cost() {
    let command = Command::ChooseFarm {
        construction_payment: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![],
            stables: vec![CellId::new(4, 2).unwrap()],
        },
        room_costs: vec![],
        renovation_cost: None,
        decline_hedge_keeper: false,
        wood_carver: Some(FarmDiscount::Stables {}),
        wood_substitution: None,
    };
    let decoded: Command = serde_json::from_value(serde_json::to_value(&command).unwrap()).unwrap();
    assert_eq!(decoded, command);
    let game = Game::new(3, 0).unwrap();
    let decision = game.record_decision(&command).unwrap().unwrap();
    let restored: record::RecordDecision =
        serde_json::from_value(serde_json::to_value(&decision).unwrap()).unwrap();
    assert_eq!(restored.resolve(&game).unwrap(), command);
}
#[test]
fn k_wood_carver_free_improvement_consumes_shared_round_and_no_double_wrapper() {
    let mut game = fixture(&[CardId::FishingRod]);
    game.state.players[0].inventory.clear();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let cost = cards::CostChoice::WoodCarver {
        base: Box::new(cards::CostChoice::Resources),
    };
    assert!(game.legal_actions().contains(&Command::ChooseCard {
        player: 0,
        card: CardId::FishingRod,
        cost: cost.clone()
    }));
    assert!(
        game.state
            .card_table
            .prepare_play(
                0,
                CardId::FishingRod,
                &Inventory::new(),
                cards::CostChoice::WoodCarver {
                    base: Box::new(cost.clone())
                },
                None,
                1
            )
            .is_err()
    );
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::FishingRod,
            cost,
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FishingRod)
    );
    assert!(game.wood_carver_available(0).is_none());
    assert!(game.state.players[0].inventory.is_empty());
}
#[test]
fn k_wood_carver_only_one_room_in_combined_build_gets_discount() {
    let farm = crate::farm::Farm::new();
    let stock = goods(&[(Good::Wood, 9), (Good::Reed, 4)]);
    let unit = goods(&[(Good::Wood, 5), (Good::Reed, 2)]);
    let stable_costs = (0..=4)
        .map(|count| vec![goods(&[(Good::Wood, count * 2)])])
        .collect::<Vec<_>>();
    let plans = farm.legal_build_plans(
        &stock,
        &[unit],
        &stable_costs,
        crate::farm::BuildPlanOptions {
            wood_carver: true,
            stable_stone_payment: false,
            stable_wood_costs: Some(&[0, 2, 4, 6, 8]),
            maximum_rooms: 13,
            franki_room_costs: None,
            single_room_costs: None,
            compact_designer: false,
            stored_reed: None,
            expert_builder: None,
        },
    );
    assert!(plans.iter().any(
        |(plan, _, _, scope)| matches!(plan,FarmPlan::Build {rooms,stables}
        if rooms.len()==2&&stables.is_empty())
            && matches!(scope, Some(FarmDiscount::Room { .. }))
    ));
    let too_small = goods(&[(Good::Wood, 8), (Good::Reed, 4)]);
    assert!(
        !farm
            .legal_build_plans(
                &too_small,
                &[goods(&[(Good::Wood, 5), (Good::Reed, 2)])],
                &stable_costs,
                crate::farm::BuildPlanOptions {
                    wood_carver: true,
                    stable_stone_payment: false,
                    stable_wood_costs: Some(&[0, 2, 4, 6, 8]),
                    maximum_rooms: 13,
                    franki_room_costs: None,
                    single_room_costs: None,
                    compact_designer: false,
                    stored_reed: None,
                    expert_builder: None,
                },
            )
            .iter()
            .any(|(plan, _, _, _)| matches!(plan,FarmPlan::Build {rooms,..} if rooms.len()==2))
    );
}

#[test]
fn k_wood_carver_rejects_substituted_wood_in_clay_and_stone_room_quotes() {
    let mut game = fixture(&[CardId::FrameBuilder]);
    for material in [HouseMaterial::Clay, HouseMaterial::Stone] {
        let (farm, _) = game.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap();
        game.state.players[0].farm = farm;
        assert_eq!(game.state.players[0].farm.material(), material);
        let cell = CellId::new(2, 0).unwrap();
        let plan = FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        };
        let choice = cards::RoomCostChoice::Modified {
            base_card: None,
            substitutions: cards::HouseCostPlan {
                miser: false,
                cat_lover: None,
                spars: None,
                construction_discount: None,
                contractor_resource: None,
                expert_builder: Default::default(),
                designer: None,
                reed: cards::ReedCostPlan::Ordinary,
                frame: Some(if material == HouseMaterial::Clay {
                    cards::FrameMaterial::Clay
                } else {
                    cards::FrameMaterial::Stone
                }),
            },
        };
        let context = crate::farm_actions::FarmCostContext {
            decline_hedge_keeper: false,
            wood_substitution: None,
            grant: None,
            work_turn: None,
        };
        let ordinary = game
            .quote_farm_cost(
                0,
                &game.state.players[0].farm,
                &plan,
                &[choice],
                None,
                context,
            )
            .unwrap();
        assert_eq!(ordinary.get(&Good::Wood), Some(&1));
        assert!(
            game.quote_farm_discounted(
                0,
                &game.state.players[0].farm,
                &plan,
                &[choice],
                None,
                context,
                Some(FarmDiscount::Room { cell })
            )
            .is_err()
        );
        assert!(game.wood_carver_available(0).is_some());
    }
}

#[test]
fn k_wood_carver_later_connected_room_is_discounted_in_its_ordered_build() {
    let mut game = fixture(&[]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 9), (Good::Reed, 4)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
            stables: vec![],
        },
        room_costs: vec![cards::RoomCostChoice::Ordinary; 2],
        renovation_cost: None,
        decline_hedge_keeper: false,
        wood_carver: Some(FarmDiscount::Room {
            cell: CellId::try_from(3).unwrap(),
        }),
    };
    assert!(
        game.legal_actions().contains(&command),
        "the second room is connected through the first room of this same ordered build"
    );
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert!(game.state.players[0].inventory.is_empty());
    let payments: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::PaymentBody)
        .map(|event| event.farm.as_ref().unwrap().cost.clone())
        .collect();
    assert_eq!(
        payments,
        vec![
            goods(&[(Good::Wood, 5), (Good::Reed, 2)]),
            goods(&[(Good::Wood, 4), (Good::Reed, 2)])
        ]
    );
    let source = game
        .state
        .card_table
        .activation(CardId::WoodCarver)
        .unwrap();
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source.event_id
        }),
        1
    );
}

fn changed_carver_source(game: &mut Game, remove: bool) {
    let mut wire = serde_json::to_value(&game.state.card_table).unwrap();
    let card = serde_json::to_value(CardId::WoodCarver).unwrap();
    if remove {
        wire["owned"][0]
            .as_array_mut()
            .unwrap()
            .retain(|id| id != &card);
        wire["hands"][0].as_array_mut().unwrap().push(card.clone());
        wire["activations"]
            .as_array_mut()
            .unwrap()
            .retain(|played| played["card"] != card);
    } else {
        let old = game
            .state
            .card_table
            .activation(CardId::WoodCarver)
            .unwrap()
            .event_id;
        let fresh = game.allocate_id().unwrap();
        wire["activations"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|played| played["card"] == card)
            .unwrap()["activation"]["event_id"] = fresh.into();
        wire["play_history"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|played| played["event_id"] == old)
            .unwrap()["event_id"] = fresh.into();
    }
    game.state.card_table = serde_json::from_value(wire).unwrap();
}

#[test]
fn k_wood_carver_selected_activation_is_rechecked_before_payment_and_after_payment() {
    for improvement in [false, true] {
        let mut selected = fixture(if improvement {
            &[CardId::Sawhorse]
        } else {
            &[]
        });
        selected.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
        let source = selected
            .state
            .card_table
            .activation(CardId::WoodCarver)
            .unwrap()
            .event_id;
        apply(
            &mut selected,
            Command::Place {
                player: 0,
                worker: 0,
                space: if improvement {
                    "starting_player"
                } else {
                    "build_rooms_or_stables"
                }
                .into(),
            },
        );
        until(&mut selected, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        let choose = if improvement {
            Command::ChooseCard {
                player: 0,
                card: CardId::Sawhorse,
                cost: cards::CostChoice::WoodCarver {
                    base: Box::new(cards::CostChoice::Resources),
                },
            }
        } else {
            selected.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, wood_carver: Some(FarmDiscount::Stables {}), .. } if rooms.is_empty() && stables.len() == 1)).unwrap()
        };
        apply(&mut selected, choose);
        let stages = if improvement {
            [Stage::CardPaymentBody, Stage::CardBody]
        } else {
            [Stage::PaymentBody, Stage::FarmBody]
        };
        for stage in stages {
            let mut checkpoint = selected.clone();
            until(&mut checkpoint, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == stage)
            });
            assert_eq!(
                checkpoint.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                    activation_event_id: source
                }),
                0,
                "payment must not consume the source before the successful body"
            );
            if matches!(stage, Stage::CardBody | Stage::FarmBody) {
                assert!(
                    checkpoint.state.players[0].inventory.is_empty(),
                    "the selected one-wood payment has already succeeded"
                );
            }
            for remove in [true, false] {
                let mut game = checkpoint.clone();
                changed_carver_source(&mut game, remove);
                let before = game.clone();
                assert!(
                    game.apply("changed-carver-before-body", Command::Advance)
                        .is_err(),
                    "the exact selected activation must remain active at {stage:?}"
                );
                assert_eq!(game, before);
                assert_eq!(
                    game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                        activation_event_id: source
                    }),
                    0
                );
            }
        }
    }
}

#[test]
fn k_wood_carver_sawhorse_free_stable_cannot_spend_the_rooms_wood_discount() {
    for room in [false, true] {
        let mut game = fixture(&[CardId::Sawhorse]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Sawhorse,
                cost: cards::CostChoice::Resources,
            },
        );
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state.phase == Phase::Work
                && game.state.current_player == Some(0)
                && game.state.pending.is_none()
                && game.state.lifecycle.is_empty()
        });
        let stock = game.state.players[0].inventory.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "build_rooms_or_stables".into(),
            },
        );
        until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        let cell = CellId::try_from(2).unwrap();
        let plan = FarmPlan::Build {
            rooms: if room { vec![cell] } else { vec![] },
            stables: vec![CellId::try_from(14).unwrap()],
        };
        let invalid = Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            player: 0,
            plan: plan.clone(),
            room_costs: if room {
                vec![cards::RoomCostChoice::Ordinary]
            } else {
                vec![]
            },
            renovation_cost: None,
            decline_hedge_keeper: false,
            wood_carver: Some(FarmDiscount::Stables {}),
        };
        assert!(
            !game.legal_actions().contains(&invalid),
            "Sawhorse already makes this stable free"
        );
        let before = game.clone();
        assert!(
            game.apply("no-discount-through-free-stable", invalid)
                .is_err()
        );
        assert_eq!(game, before);
        apply(
            &mut game,
            Command::ChooseFarm {
                wood_substitution: None,
                construction_payment: None,
                player: 0,
                plan,
                room_costs: if room {
                    vec![cards::RoomCostChoice::Ordinary]
                } else {
                    vec![]
                },
                renovation_cost: None,
                decline_hedge_keeper: false,
                wood_carver: room.then_some(FarmDiscount::Room { cell }),
            },
        );
        until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(
            game.state.players[0].farm.room_count(),
            if room { 3 } else { 2 }
        );
        assert_eq!(game.state.players[0].farm.stables().len(), 1);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0),
            stock[&Good::Wood] - if room { 4 } else { 0 }
        );
        assert_eq!(game.wood_carver_available(0).is_some(), !room);
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: game
                    .state
                    .card_table
                    .activation(CardId::Sawhorse)
                    .unwrap()
                    .event_id
            }),
            1
        );
    }
}

#[test]
fn k_wood_carver_normal_hand_discount_shared_with_stables_save_retry_undo_record() {
    assert_eq!(cards::metadata(CardId::BreadPaddle).deck, Some(Deck::K));
    assert_eq!(
        cards::card(CardId::BreadPaddle).unwrap().cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1)])
        }
    );
    let seed = (0..2000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands;
            [CardId::WoodCarver, CardId::BreadPaddle]
                .iter()
                .all(|card| hands[0].contains(card))
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::WoodCarver,
            cost: cards::CostChoice::Resources,
        },
    );
    crate::e_crop_tests::drive(&mut game, |game| {
        game.state.round == 1
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "forest".into(),
        },
    );
    crate::e_crop_tests::drive(&mut game, |game| {
        game.state.round == 2
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
    let checkpoint = game.clone();
    let wood = game.state.players[0]
        .inventory
        .get(&Good::Wood)
        .copied()
        .unwrap_or(0);
    assert!(wood >= 3);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let request = Command::ChooseCard {
        player: 0,
        card: CardId::BreadPaddle,
        cost: cards::CostChoice::WoodCarver {
            base: Box::new(cards::CostChoice::Resources),
        },
    };
    assert!(game.legal_actions().contains(&request));
    let accepted = game
        .apply("normal-carver-discount", request.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-carver-discount", request).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    until(&mut saved, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Wood),
        Some(&wood)
    );
    assert!(game.wood_carver_available(0).is_none());
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, checkpoint.state);
    assert_eq!(saved.record(), checkpoint.record());
    crate::e_crop_tests::drive(&mut game, |game| {
        game.state.round == 2
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    assert!(
        game.legal_actions().iter().all(|command| !matches!(
            command,
            Command::ChooseFarm {
                wood_carver: Some(_),
                ..
            }
        )),
        "the improvement and stable share one round allowance"
    );
    let stable = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Build {rooms,stables}, wood_carver: None, .. } if rooms.is_empty() && stables.len()==1)).unwrap();
    apply(&mut game, stable);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Wood),
        Some(&(wood - 2))
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}
