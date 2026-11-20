use super::*;
use crate::farm::{CellId, FarmPlan};
fn cell(x: u8, y: u8) -> CellId {
    CellId::new(x, y).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("overseer-{}", game.ledger.len()), command)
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
    panic!("Fence Overseer boundary not reached");
}
fn fixture(extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut ids = vec![CardId::try_from(101312).unwrap()];
    ids.extend(extra);
    game.state.card_table = CardTable::new([ids.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for id in ids {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                id,
                &goods(&[(Good::Food, 100)]),
                cards::CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game
}
#[test]
fn k_fence_overseer_printed_and_actual_stable_after_opportunity() {
    let d = cards::card(CardId::try_from(101312).unwrap()).expect("classic K312 executes");
    assert_eq!(d.printed_points, 0);
    let mut game = fixture(&[CardId::Architect]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 4)]);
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
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            wood_substitution: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell(4, 2), cell(3, 2)],
            },
            room_costs: vec![],
            renovation_cost: None,
            decline_hedge_keeper: false,
            wood_carver: None,
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::try_from(101312).unwrap())
        })
    });
    assert_eq!(game.state.players[0].farm.stables().len(), 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
}
fn choose_source(game: &mut Game, card: CardId) {
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|c| c.source_card == card)
        .unwrap()
        .key;
    apply(game, Command::ChooseEffect { player: 0, key });
}
fn farm_choice(game: &mut Game, plan: FarmPlan) {
    let room_costs = match &plan {
        FarmPlan::Build { rooms, .. } => vec![cards::RoomCostChoice::Ordinary; rooms.len()],
        _ => vec![],
    };
    apply(
        game,
        Command::ChooseFarm {
            construction_payment: None,
            wood_substitution: None,
            player: 0,
            plan,
            room_costs,
            renovation_cost: None,
            decline_hedge_keeper: false,
            wood_carver: None,
        },
    );
}
fn grant_ready(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|p| p.space == "farm_grant" && p.stage == Stage::ActionChoice)
}
fn fence(game: &Game, cell: CellId) -> FarmPlan {
    FarmPlan::Fence {
        edges: cell
            .edges()
            .into_iter()
            .filter(|e| !game.state.players[0].farm.fences().contains(e))
            .collect(),
    }
}
#[test]
fn k_fence_overseer_only_actual_new_stable_save_retry_undo_and_source_guard() {
    let mut game = fixture(&[CardId::Architect]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(2, 2)],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Wood, 4)]);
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
    farm_choice(
        &mut game,
        FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(4, 2), cell(3, 2)],
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::FenceOverseer)
        })
    });
    choose_source(&mut game, CardId::FenceOverseer);
    until(&mut game, grant_ready);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    let pending = game.state.pending.as_ref().unwrap();
    assert!(
        matches!(pending.granted_action.as_ref().unwrap().base_action(),
        cards::GrantedAction::FenceNewStable {eligible_cells} if eligible_cells==&vec![cell(3,2),cell(4,2)])
    );
    let wrong = Command::ChooseFarm {
        construction_payment: None,
        wood_substitution: None,
        player: 0,
        plan: fence(&game, cell(2, 2)),
        room_costs: vec![],
        renovation_cost: None,
        decline_hedge_keeper: false,
        wood_carver: None,
    };
    let checkpoint = game.clone();
    assert!(game.apply("old-stable", wrong).is_err());
    assert_eq!(game, checkpoint);
    let command = Command::ChooseFarm {
        construction_payment: None,
        wood_substitution: None,
        player: 0,
        plan: fence(&game, cell(4, 2)),
        room_costs: vec![],
        renovation_cost: None,
        decline_hedge_keeper: false,
        wood_carver: None,
    };
    let mut forged = game.clone();
    forged.state.pending.as_mut().unwrap().granted_action =
        Some(cards::GrantedAction::FenceNewStable {
            eligible_cells: vec![cell(2, 2)],
        });
    assert!(forged.apply("forged-scope", command.clone()).is_err());
    let mut lost = game.clone();
    lost.state.card_table = CardTable::new([vec![], vec![], vec![], vec![], vec![]]).unwrap();
    assert!(lost.apply("lost-source", command.clone()).is_err());
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let outcome = game.apply("new-stable-pasture", command.clone()).unwrap();
    assert_eq!(
        game.apply("new-stable-pasture", command.clone()).unwrap(),
        outcome
    );
    assert_eq!(saved.apply("new-stable-pasture", command).unwrap(), outcome);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].farm.pastures().len(), 1);
    assert_eq!(game.state.players[0].farm.fences().len(), 4);
    let activation = game
        .state
        .card_table
        .activation(CardId::FenceOverseer)
        .unwrap()
        .event_id;
    assert!(
        game.source_used_in_round(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        })
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert!(
        !game.source_used_in_round(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        })
    );
}
#[test]
fn k_fence_overseer_adjacent_single_cell_and_hedge_whole_plan() {
    let mut game = fixture(&[CardId::HedgeKeeper]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(4, 2)],
        })
        .unwrap()
        .0;
    let grant = cards::GrantedAction::FenceNewStable {
        eligible_cells: vec![cell(4, 2)],
    };
    let two_pastures = FarmPlan::Fence {
        edges: cell(4, 2)
            .edges()
            .into_iter()
            .chain(cell(3, 2).edges())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    };
    assert!(
        game.quote_farm_cost(
            0,
            &game.state.players[0].farm,
            &two_pastures,
            &[],
            None,
            crate::farm_actions::FarmCostContext {
                decline_hedge_keeper: false,
                wood_substitution: None,
                grant: Some(&grant),
                work_turn: Some(777)
            }
        )
        .unwrap()
        .is_empty()
    );
    let shared = cell(4, 2)
        .edges()
        .into_iter()
        .find(|edge| cell(3, 2).edges().contains(edge))
        .unwrap();
    let rectangle = FarmPlan::Fence {
        edges: cell(4, 2)
            .edges()
            .into_iter()
            .chain(cell(3, 2).edges())
            .filter(|e| *e != shared)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    };
    assert!(
        game.granted_farm_choices(0, &grant)
            .iter()
            .all(|c| c.plan != rectangle)
    );
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(fence(&game, cell(4, 2)))
        .unwrap()
        .0;
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(2, 0)],
        })
        .unwrap()
        .0;
    let distant = cards::GrantedAction::FenceNewStable {
        eligible_cells: vec![cell(2, 0)],
    };
    assert!(game.granted_farm_choices(0, &distant).is_empty());
    let old = cards::GrantedAction::FenceNewStable {
        eligible_cells: vec![cell(4, 2)],
    };
    assert!(game.granted_farm_choices(0, &old).is_empty());
}
#[test]
fn k_fence_overseer_stableman_second_fence_reacts_and_round_limit_stops_loop() {
    let mut game = fixture(&[CardId::Stableman]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 4), (Good::Food, 1)]);
    if !game.state.spaces.iter().any(|s| s.id == "fences") {
        game.state.spaces.push(round_space("fences"));
    }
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
    let plan = fence(&game, cell(4, 2));
    farm_choice(&mut game, plan);
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Stableman))
    });
    choose_source(&mut game, CardId::Stableman);
    until(&mut game, grant_ready);
    farm_choice(
        &mut game,
        FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(3, 2)],
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::FenceOverseer)
        })
    });
    choose_source(&mut game, CardId::FenceOverseer);
    until(&mut game, grant_ready);
    let plan = fence(&game, cell(3, 2));
    farm_choice(&mut game, plan);
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Stableman))
    });
    choose_source(&mut game, CardId::Stableman);
    until(&mut game, grant_ready);
    farm_choice(
        &mut game,
        FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(2, 2)],
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.stables().len(), 2);
    assert_eq!(game.state.players[0].farm.pastures().len(), 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    let activation = game
        .state
        .card_table
        .activation(CardId::FenceOverseer)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    game.state.round += 1;
    assert!(
        !game.source_used_in_round(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        })
    );
    let stable_bodies = game
        .state
        .trace
        .iter()
        .filter(|e| {
            e.stage == Stage::FarmBody
                && e.operation
                    .as_ref()
                    .is_some_and(|o| o.target == "stable-build")
        })
        .count();
    assert_eq!(stable_bodies, 2);
}
#[test]
fn k_fence_overseer_waits_for_raw_conversion_to_fund_the_new_stable_fence() {
    let mut game = fixture(&[]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Grain, 1)]);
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
    farm_choice(
        &mut game,
        FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(4, 2)],
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing.operation.target == "stable-build" && timing.boundary == Boundary::After
        })
    });
    assert!(game.timing_observation().unwrap().choices.is_empty());
    let source_operation = game.timing_observation().unwrap().operation;
    let convert = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    assert!(game.legal_actions().contains(&convert));
    assert!(
        game.legal_actions()
            .contains(&Command::FinishTiming { player: 0 })
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    apply(&mut game, convert.clone());
    apply(&mut saved, convert);
    for current in [&mut game, &mut saved] {
        until(current, |g| {
            g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::FenceOverseer)
            })
        });
        assert_eq!(
            current.timing_observation().unwrap().operation,
            source_operation
        );
        choose_source(current, CardId::FenceOverseer);
        until(current, grant_ready);
        let plan = fence(current, cell(4, 2));
        farm_choice(current, plan);
        until(current, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(current.state.players[0].farm.pastures().len(), 1);
        assert_eq!(current.state.players[0].farm.fences().len(), 4);
        assert_eq!(current.state.players[0].inventory.get(&Good::Food), None);
        assert_eq!(current.state.players[0].inventory.get(&Good::Grain), None);
    }
    assert_eq!(game, saved);
}
