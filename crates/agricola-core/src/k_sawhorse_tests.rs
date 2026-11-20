use super::*;
#[test]
fn k_sawhorse_printed_contract() {
    let id = CardId::try_from(101121).unwrap();
    let d = cards::card(id).expect("Sawhorse must execute");
    assert_eq!(
        d.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 2)])
        }
    );
    assert_eq!(d.prerequisite, cards::Prerequisite::None);
    assert_eq!(d.printed_points, 0);
}

use crate::farm::{CellId, FarmPlan};
use crate::farm_actions::FarmCostContext;
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("sawhorse-{}", game.ledger.len()), command)
        .unwrap();
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..120 {
        if stop(game) {
            return;
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::FinishTiming { .. }))
            .or_else(|| game.recommend())
            .expect("action continues");
        apply(game, command);
    }
    panic!("Sawhorse boundary not reached");
}
fn fixture(extra: &[CardId]) -> Game {
    fixture_with_hand(extra, &[])
}
fn fixture_with_hand(extra: &[CardId], hand: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut cards = vec![CardId::Sawhorse];
    cards.extend(extra);
    game.state.card_table = CardTable::new([
        cards.iter().chain(hand).copied().collect(),
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in cards {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Wood, 100), (Good::Food, 100)]),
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
fn quote(game: &Game, plan: &FarmPlan, grant: Option<&cards::GrantedAction>) -> Inventory {
    let rooms = match plan {
        FarmPlan::Build { rooms, .. } => vec![cards::RoomCostChoice::Ordinary; rooms.len()],
        _ => vec![],
    };
    game.quote_farm_cost(
        0,
        &game.state.players[0].farm,
        plan,
        &rooms,
        None,
        FarmCostContext {
            decline_hedge_keeper: false,
            wood_substitution: None,
            grant,
            work_turn: None,
        },
    )
    .unwrap()
}
fn start_build(game: &mut Game, plan: FarmPlan) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let room_costs = match &plan {
        FarmPlan::Build { rooms, .. } => vec![cards::RoomCostChoice::Ordinary; rooms.len()],
        _ => vec![],
    };
    apply(
        game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            plan,
            room_costs,
            renovation_cost: None,
        },
    );
}
#[test]
fn k_sawhorse_first_stable_only_and_success_consumption_save_retry_undo() {
    let mut game = fixture(&[CardId::AlternativeDesigner]);
    let activation = game
        .state
        .card_table
        .activation(CardId::Sawhorse)
        .unwrap()
        .event_id;
    let stable = FarmPlan::Build {
        rooms: vec![],
        stables: vec![CellId::new(4, 2).unwrap()],
    };
    assert!(quote(&game, &stable, None).is_empty());
    assert!(
        game.quote_farm_cost(
            0,
            &game.state.players[0].farm,
            &stable,
            &[],
            None,
            FarmCostContext {
                wood_substitution: Some(cards::WoodReplacement { clay: 1, stone: 0 }),
                ..FarmCostContext::default()
            },
        )
        .is_err()
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    let mixed = FarmPlan::Build {
        rooms: vec![CellId::new(0, 1).unwrap()],
        stables: vec![CellId::new(4, 2).unwrap(), CellId::new(3, 2).unwrap()],
    };
    assert_eq!(
        quote(&game, &mixed, None),
        goods(&[(Good::Wood, 7), (Good::Reed, 2)])
    );
    let before = game.state.clone();
    start_build(&mut game, stable);
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::FarmBody)
    });
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("actual-free-stable", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("actual-free-stable", Command::Advance).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        restored
            .apply("actual-free-stable", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(game, restored);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&20));
    let next = FarmPlan::Build {
        rooms: vec![],
        stables: vec![CellId::new(3, 2).unwrap()],
    };
    assert_eq!(quote(&game, &next, None), goods(&[(Good::Wood, 2)]));
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
}
#[test]
fn k_sawhorse_free_grant_also_consumes_next_stable_and_groom_price_is_free() {
    let game = fixture(&[]);
    let plan = FarmPlan::Build {
        rooms: vec![],
        stables: vec![CellId::new(4, 2).unwrap()],
    };
    assert!(
        quote(
            &game,
            &plan,
            Some(&cards::GrantedAction::BuildStable {
                cost: goods(&[(Good::Wood, 1)])
            })
        )
        .is_empty()
    );
    let mut game = fixture(&[CardId::Stableman]);
    crate::set_current_round_space_for_test(&mut game, "fences");
    game.state.players[0].inventory.insert(Good::Wood, 100);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fences".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let plan = FarmPlan::Fence {
        edges: CellId::new(4, 2).unwrap().edges().into_iter().collect(),
    };
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            plan,
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.space == "farm_grant" && p.stage == Stage::ActionChoice)
    });
    let plan=game.legal_actions().into_iter().find(|c|matches!(c,Command::ChooseFarm{plan:FarmPlan::Build{stables,..},..} if !stables.is_empty())).unwrap();
    apply(&mut game, plan);
    until(&mut game, |g| g.state.players[0].farm.stables().len() == 1);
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
#[test]
fn k_sawhorse_ordinal_fences_include_other_free_pieces_and_precede_hedge_keeper() {
    for existing in 0..=15 {
        for new in 0..=15 - existing {
            for base in 0..=new {
                let expected = (existing + base + 1..=existing + new)
                    .filter(|n| n % 3 == 0)
                    .count() as u32;
                assert_eq!(
                    cards::sawhorse_fence_discount(existing, new, base),
                    expected
                );
            }
        }
    }
    let plain = fixture(&[]);
    let hedge = fixture(&[CardId::HedgeKeeper, CardId::AlternativeDesigner]);
    let plan = FarmPlan::Fence {
        edges: CellId::new(4, 2).unwrap().edges().into_iter().collect(),
    };
    assert_eq!(quote(&plain, &plan, None), goods(&[(Good::Wood, 3)]));
    assert_eq!(quote(&hedge, &plan, None), goods(&[(Good::Wood, 1)]));
    assert!(quote(&hedge, &plan, Some(&cards::GrantedAction::FenceSingleSpace)).is_empty());
    assert!(
        hedge
            .quote_farm_cost(
                0,
                &hedge.state.players[0].farm,
                &plan,
                &[],
                None,
                FarmCostContext {
                    wood_substitution: Some(cards::WoodReplacement { clay: 1, stone: 0 }),
                    grant: Some(&cards::GrantedAction::FenceSingleSpace),
                    ..FarmCostContext::default()
                },
            )
            .is_err()
    );
}

#[test]
fn k_sawhorse_failed_body_does_not_consume_and_multiple_actual_stables_use_one() {
    let stable = CellId::new(4, 2).unwrap();
    let mut game = fixture(&[]);
    start_build(
        &mut game,
        FarmPlan::Build {
            rooms: vec![],
            stables: vec![stable],
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::FarmBody)
    });
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![stable],
        })
        .unwrap()
        .0;
    let before = game.clone();
    assert!(
        game.apply("invalid-free-stable-body", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: game
                .state
                .card_table
                .activation(CardId::Sawhorse)
                .unwrap()
                .event_id
        }),
        0
    );
    let mut game = fixture(&[]);
    start_build(
        &mut game,
        FarmPlan::Build {
            rooms: vec![],
            stables: vec![stable, CellId::new(3, 2).unwrap()],
        },
    );
    until(&mut game, |g| g.state.players[0].farm.stables().len() == 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&18));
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

#[test]
fn k_sawhorse_affordable_fence_is_in_legal_candidates() {
    let mut game = fixture(&[]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 3)]);
    let budget = game.fence_piece_budget(0, &game.state.players[0].inventory, None, None);
    assert_eq!(budget, 4);
    assert!(game.state.players[0].farm.has_legal_fence_plan(budget));
    game.state.players[0].inventory.clear();
    assert_eq!(
        game.fence_piece_budget(0, &game.state.players[0].inventory, None, None),
        0
    );
}

fn enter_groom_choice(wood: u32) -> Game {
    let mut game = fixture(&[CardId::Groom]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Renovate {
            route: farm::RenovationRoute::DirectToStone,
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = if wood == 0 {
        Inventory::new()
    } else {
        goods(&[(Good::Wood, wood)])
    };
    game.state.lifecycle.clear();
    game.state.phase = Phase::RoundStart;
    game.state.round = 2;
    let round = game.operation("round", None).unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::RoundStart,
        2,
        &round,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    ));
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Groom)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Groom)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    game
}

#[test]
fn k_sawhorse_zero_wood_free_stable_is_an_actual_legal_choice() {
    let mut game = fixture(&[]);
    game.state.players[0].inventory.clear();
    assert!(game.has_farm_action(0, "build_rooms_or_stables"));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let stable = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. } if rooms.is_empty() && stables.len() == 1)).expect("unused Sawhorse makes a real stable affordable at zero Wood");
    apply(&mut game, stable);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn k_sawhorse_exact_room_budget_also_offers_a_free_stable() {
    let mut game = fixture(&[]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let mixed = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. } if rooms.len() == 1 && stables.len() == 1)).expect("the free stable does not require a second stable's Wood budget");
    apply(&mut game, mixed);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn k_sawhorse_groom_zero_wood_advertised_stable_can_be_selected() {
    let mut game = enter_groom_choice(0);
    let stable = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. } if rooms.is_empty() && stables.len() == 1)).expect("Groom advertises the Sawhorse free stable");
    game.apply("groom-zero-wood-free-stable", stable)
        .expect("the advertised free stable must be selectable");
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn k_sawhorse_groom_fixed_wood_fee_is_replaced_at_actual_payment() {
    let mut game = enter_groom_choice(1);
    let stable = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. } if rooms.is_empty() && stables.len() == 1)).unwrap();
    apply(&mut game, stable);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
}

#[test]
fn k_sawhorse_paid_free_stable_rechecks_source_at_actual_body() {
    let mut game = fixture(&[]);
    game.state.players[0].inventory.clear();
    start_build(
        &mut game,
        FarmPlan::Build {
            rooms: vec![],
            stables: vec![CellId::new(4, 2).unwrap()],
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FarmBody)
    });
    let activation = game
        .state
        .card_table
        .activation(CardId::Sawhorse)
        .unwrap()
        .event_id;
    game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = game.clone();
    assert!(
        game.apply("lost-free-stable-source-at-body", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    assert!(game.state.players[0].farm.stables().is_empty());
}

#[test]
fn k_sawhorse_paid_fences_recheck_source_at_actual_body() {
    let mut game = fixture(&[]);
    crate::set_current_round_space_for_test(&mut game, "fences");
    game.state.players[0].inventory = goods(&[(Good::Wood, 3)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fences".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Fence {
                edges: CellId::new(4, 2).unwrap().edges().into_iter().collect(),
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FarmBody)
    });
    assert!(game.state.players[0].inventory.is_empty());
    let activation = game
        .state
        .card_table
        .activation(CardId::Sawhorse)
        .unwrap()
        .event_id;
    game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = game.clone();
    assert!(
        game.apply("lost-fence-discount-at-body", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
    assert!(game.state.players[0].farm.fences().is_empty());
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
}

#[test]
fn k_sawhorse_hedge_keeper_order_keeps_one_wood_due_for_four_fences() {
    for wood in [0, 1] {
        let mut game = fixture(&[CardId::HedgeKeeper]);
        crate::set_current_round_space_for_test(&mut game, "fences");
        game.state.players[0].inventory = if wood == 0 {
            Inventory::new()
        } else {
            goods(&[(Good::Wood, 1)])
        };
        if wood == 0 {
            assert!(!game.has_farm_action(0, "fences"));
            assert!(!game.legal_actions().iter().any(
                |command| matches!(command, Command::Place { space, .. } if space == "fences")
            ));
            let before = game.clone();
            assert!(
                game.apply(
                    "unaffordable-sawhorse-hedge",
                    Command::Place {
                        player: 0,
                        worker: 0,
                        space: "fences".into()
                    }
                )
                .is_err()
            );
            assert_eq!(game, before);
        } else {
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "fences".into(),
                },
            );
            until(&mut game, |g| {
                g.state.lifecycle.is_empty()
                    && g.state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            });
            let plan = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Fence { edges }, .. } if edges.len() == 4)).expect("one Wood funds the completed pasture");
            apply(&mut game, plan);
            until(&mut game, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
            assert_eq!(game.state.players[0].farm.fences().len(), 4);
            assert!(game.state.players[0].inventory.is_empty());
        }
    }
}

#[test]
fn k_sawhorse_hedge_keeper_order_fifteen_physical_fences_cost_eight_wood() {
    let game = fixture(&[CardId::HedgeKeeper]);
    let cells = [
        CellId::new(2, 1).unwrap(),
        CellId::new(3, 1).unwrap(),
        CellId::new(4, 1).unwrap(),
        CellId::new(2, 2).unwrap(),
        CellId::new(3, 2).unwrap(),
        CellId::new(4, 2).unwrap(),
    ];
    let mut counts = BTreeMap::new();
    for cell in cells {
        for edge in cell.edges() {
            *counts.entry(edge).or_insert(0) += 1;
        }
    }
    let mut edges: BTreeSet<_> = counts
        .into_iter()
        .filter_map(|(edge, count)| (count == 1).then_some(edge))
        .collect();
    for row in 1..=2 {
        let left = CellId::new(2, row).unwrap();
        let right = CellId::new(3, row).unwrap();
        edges.extend(
            left.edges()
                .into_iter()
                .filter(|edge| right.edges().contains(edge)),
        );
    }
    for column in 2..=4 {
        let top = CellId::new(column, 1).unwrap();
        let bottom = CellId::new(column, 2).unwrap();
        edges.extend(
            top.edges()
                .into_iter()
                .filter(|edge| bottom.edges().contains(edge)),
        );
    }
    assert_eq!(edges.len(), 15);
    let plan = FarmPlan::Fence {
        edges: edges.into_iter().collect(),
    };
    assert!(game.state.players[0].farm.plan(plan.clone()).is_ok());
    assert_eq!(quote(&game, &plan, None), goods(&[(Good::Wood, 8)]));
}

#[test]
fn k_sawhorse_mini_pasture_shared_edge_uses_only_three_new_physical_fences() {
    let mut game = fixture_with_hand(&[CardId::HedgeKeeper], &[CardId::MiniPasture]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Fence {
            edges: CellId::new(4, 2).unwrap().edges().into_iter().collect(),
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    let existing = game.state.players[0].farm.fences().clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::MiniPasture,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state.pending.as_ref().is_some_and(|pending| {
                pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
            })
    });
    let edges: Vec<_> = CellId::new(3, 2)
        .unwrap()
        .edges()
        .into_iter()
        .filter(|edge| !existing.contains(edge))
        .collect();
    assert_eq!(edges.len(), 3);
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        plan: FarmPlan::Fence { edges },
        room_costs: vec![],
        renovation_cost: None,
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.fences().len(), 7);
    assert!(game.state.players[0].inventory.is_empty());
    let hedge = game
        .state
        .card_table
        .activation(CardId::HedgeKeeper)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: hedge
        }),
        0,
        "the shared edge and ordinal6 are already inside Mini Pasture's free perimeter"
    );
    let fact = game
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::FarmBody
                && event
                    .farm
                    .as_ref()
                    .is_some_and(|fact| matches!(fact.plan, FarmPlan::Fence { .. }))
        })
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert!(fact.cost.is_empty());
}

#[test]
fn k_sawhorse_delivery_reservations_and_placer_marker_bound_fence_candidates() {
    let mut game = fixture(&[CardId::FenceDeliveryman, CardId::FencePlacer]);
    game.state
        .card_table
        .place_fence_marker(0, CardId::FencePlacer, "day_laborer".into())
        .unwrap();
    assert_eq!(game.available_fence_pieces(0, None), 6);
    assert_eq!(game.card_farm_facts(0).unbuilt_fences, 6);
    assert_eq!(
        game.fence_piece_budget(0, &goods(&[(Good::Wood, 100)]), None, None),
        6
    );
    game.state.round = 7;
    let delivery = cards::GrantedAction::FenceDelivery { maximum: 4 };
    assert_eq!(game.available_fence_pieces(0, Some(&delivery)), 10);
    assert_eq!(
        game.fence_piece_budget(0, &Inventory::new(), Some(&delivery), None),
        4
    );
    let one = FarmPlan::Fence {
        edges: CellId::new(4, 2).unwrap().edges().into_iter().collect(),
    };
    assert!(quote(&game, &one, Some(&delivery)).is_empty());
    let edges: BTreeSet<_> = [CellId::new(4, 2).unwrap(), CellId::new(3, 2).unwrap()]
        .into_iter()
        .flat_map(|cell| cell.edges())
        .collect();
    let oversized = FarmPlan::Fence {
        edges: edges.into_iter().collect(),
    };
    assert!(
        game.quote_farm_cost(
            0,
            &game.state.players[0].farm,
            &oversized,
            &[],
            None,
            FarmCostContext {
                wood_substitution: None,
                decline_hedge_keeper: false,
                grant: Some(&delivery),
                work_turn: None
            }
        )
        .is_err(),
        "Sawhorse does not add paid pieces to a delivery grant"
    );
    let mut hedged = fixture(&[
        CardId::FenceDeliveryman,
        CardId::FencePlacer,
        CardId::HedgeKeeper,
    ]);
    hedged
        .state
        .card_table
        .place_fence_marker(0, CardId::FencePlacer, "day_laborer".into())
        .unwrap();
    hedged.state.round = 7;
    assert_eq!(
        hedged.fence_piece_budget(0, &Inventory::new(), Some(&delivery), None),
        7
    );
    assert!(quote(&hedged, &oversized, Some(&delivery)).is_empty());
    let eight = boundary(&[
        CellId::new(2, 2).unwrap(),
        CellId::new(3, 2).unwrap(),
        CellId::new(4, 2).unwrap(),
    ]);
    assert_eq!(eight.len(), 8);
    let paid_extra = FarmPlan::Fence {
        edges: eight.into_iter().collect(),
    };
    assert!(
        hedged
            .quote_farm_cost(
                0,
                &hedged.state.players[0].farm,
                &paid_extra,
                &[],
                None,
                FarmCostContext {
                    wood_substitution: None,
                    decline_hedge_keeper: false,
                    grant: Some(&delivery),
                    work_turn: None
                }
            )
            .is_err()
    );
}

#[test]
fn k_sawhorse_two_placer_constructions_renew_hedge_but_not_breeder() {
    let mut game = fixture(&[
        CardId::FencePlacer,
        CardId::HedgeKeeper,
        CardId::AnimalBreeder,
    ]);
    crate::set_current_round_space_for_test(&mut game, "fences");
    game.state
        .card_table
        .place_fence_marker(0, CardId::FencePlacer, "fences".into())
        .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Food, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fences".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Fence {
                edges: CellId::new(4, 2).unwrap().edges().into_iter().collect(),
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::AnimalBreeder)
        })
    });
    let key = game.timing_observation().unwrap().choices.iter().find(|choice| choice.source_card == CardId::AnimalBreeder && matches!(&choice.effect, TimingEffect::PayThenReceive { goods: animals, .. } if animals == &goods(&[(Good::Sheep, 2)]))).unwrap().key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::FencePlacer)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::FencePlacer)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let existing = &game.state.players[0].farm.fences();
    let edges = CellId::new(3, 2)
        .unwrap()
        .edges()
        .into_iter()
        .filter(|edge| !existing.contains(edge))
        .collect();
    let second = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        plan: FarmPlan::Fence { edges },
        room_costs: vec![],
        renovation_cost: None,
    };
    assert!(game.legal_actions().contains(&second));
    apply(&mut game, second);
    for _ in 0..180 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        if let Some(timing) = game.timing_observation() {
            assert!(
                timing
                    .choices
                    .iter()
                    .all(|choice| choice.source_card != CardId::AnimalBreeder),
                "an affordable second pair must still be excluded in the same physical turn"
            );
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::FinishTiming { .. }))
            .or_else(|| game.recommend())
            .unwrap();
        apply(&mut game, command);
    }
    assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].farm.fences().len(), 7);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
    for (card, count) in [(CardId::HedgeKeeper, 2), (CardId::AnimalBreeder, 1)] {
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: game.state.card_table.activation(card).unwrap().event_id
            }),
            count
        );
    }
    let builds: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| {
            event.stage == Stage::FarmBody
                && event
                    .farm
                    .as_ref()
                    .is_some_and(|fact| matches!(fact.plan, FarmPlan::Fence { .. }))
        })
        .collect();
    assert_eq!(builds.len(), 2);
    assert_eq!(builds[0].work_turn, builds[1].work_turn);
    assert_eq!(
        builds
            .iter()
            .map(|event| event.farm.as_ref().unwrap().cost.clone())
            .collect::<Vec<_>>(),
        vec![goods(&[(Good::Wood, 1)]), goods(&[(Good::Wood, 1)])]
    );
}

#[test]
fn k_sawhorse_already_free_stable_minor_consumes_only_at_successful_body() {
    let mut game = fixture_with_hand(&[], &[CardId::Stable]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
    let activation = game
        .state
        .card_table
        .activation(CardId::Sawhorse)
        .unwrap()
        .event_id;
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Stable,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state.pending.as_ref().is_some_and(|pending| {
                pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
            })
    });
    let stable = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. } if rooms.is_empty() && stables.len() == 1)).unwrap();
    apply(&mut game, stable);
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FarmBody)
    });
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    assert!(game.state.players[0].inventory.is_empty());
    apply(&mut game, Command::Advance);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn k_sawhorse_hedge_and_base_free_prefix_overlap_is_not_a_blanket_one_wood_floor() {
    let mut game = fixture(&[CardId::HedgeKeeper]);
    let old = boundary(&[
        CellId::new(2, 2).unwrap(),
        CellId::new(3, 2).unwrap(),
        CellId::new(4, 2).unwrap(),
    ]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Fence {
            edges: old.into_iter().collect(),
        })
        .unwrap()
        .0;
    assert_eq!(game.state.players[0].farm.fences().len(), 8);
    let new_edges: Vec<_> = boundary(&[CellId::new(3, 1).unwrap(), CellId::new(4, 1).unwrap()])
        .into_iter()
        .filter(|edge| !game.state.players[0].farm.fences().contains(edge))
        .collect();
    assert_eq!(new_edges.len(), 4);
    let new = FarmPlan::Fence { edges: new_edges };
    assert!(
        quote(&game, &new, None).is_empty(),
        "physical ninth fence is free before the three Hedge Keeper pieces"
    );
    let game = fixture(&[CardId::HedgeKeeper]);
    let edges: BTreeSet<_> = [CellId::new(4, 2).unwrap(), CellId::new(3, 2).unwrap()]
        .into_iter()
        .flat_map(|cell| cell.edges())
        .collect();
    let new = FarmPlan::Fence {
        edges: edges.into_iter().collect(),
    };
    assert!(quote(&game, &new, Some(&cards::GrantedAction::FenceSingleSpace)).is_empty());
}

fn boundary(cells: &[CellId]) -> BTreeSet<farm::EdgeId> {
    let mut counts = BTreeMap::new();
    for cell in cells {
        for edge in cell.edges() {
            *counts.entry(edge).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .filter_map(|(edge, count)| (count == 1).then_some(edge))
        .collect()
}
