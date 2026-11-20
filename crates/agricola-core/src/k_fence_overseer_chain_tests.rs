use super::*;
use crate::farm::{CellId, FarmPlan};

fn cell(x: u8, y: u8) -> CellId {
    CellId::new(x, y).unwrap()
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("overseer-hedge-{}", game.ledger.len()), command)
        .unwrap();
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..150 {
        if stop(game) {
            return;
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::FinishTiming { .. }))
            .or_else(|| game.recommend())
            .expect("a live continuation");
        apply(game, command);
    }
    panic!("Fence Overseer/Hedge Keeper boundary not reached");
}

fn source_ready(game: &Game, source: CardId) -> bool {
    game.timing_observation().is_some_and(|timing| {
        timing
            .choices
            .iter()
            .any(|choice| choice.source_card == source)
    })
}

fn choose_source(game: &mut Game, source: CardId) {
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == source)
        .unwrap()
        .key;
    apply(game, Command::ChooseEffect { player: 0, key });
}

fn grant_ready(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game.state.pending.as_ref().is_some_and(|pending| {
            pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
        })
}

fn farm_command(mut plan: FarmPlan) -> Command {
    if let FarmPlan::Fence { edges } = &mut plan {
        edges.sort();
    }
    serde_json::from_value(serde_json::json!({
        "type": "choose_farm",
        "player": 0,
        "plan": plan,
        "room_costs": [],
        "renovation_cost": null,
        "wood_carver": null
    }))
    .unwrap()
}

#[test]
fn k_fence_overseer_can_save_hedge_keeper_for_the_later_free_pasture() {
    let mut game = Game::new(7, 0).unwrap();
    let ids = vec![
        CardId::FenceOverseer,
        CardId::Stableman,
        CardId::HedgeKeeper,
    ];
    game.state.card_table = CardTable::new([ids.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for id in ids {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                id,
                &goods(&[(Good::Food, 100), (Good::Wood, 10)]),
                cards::CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory = goods(&[(Good::Wood, 4), (Good::Food, 1)]);
    if !game.state.spaces.iter().any(|space| space.id == "fences") {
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
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let first = farm_command(FarmPlan::Fence {
        edges: cell(4, 2).edges().to_vec(),
    });
    let mut first = serde_json::to_value(first).unwrap();
    first["decline_hedge_keeper"] = serde_json::json!(true);
    let first: Command = serde_json::from_value(first)
        .expect("the owner can decline Hedge Keeper to save its once-turn benefit");
    apply(&mut game, first);
    until(&mut game, |game| source_ready(game, CardId::Stableman));
    let hedge_activation = game
        .state
        .card_table
        .activation(CardId::HedgeKeeper)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: hedge_activation
        }),
        0
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    choose_source(&mut game, CardId::Stableman);
    until(&mut game, grant_ready);
    apply(
        &mut game,
        farm_command(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(3, 2)],
        }),
    );
    until(&mut game, |game| source_ready(game, CardId::FenceOverseer));
    choose_source(&mut game, CardId::FenceOverseer);
    until(&mut game, grant_ready);
    let second = FarmPlan::Fence {
        edges: cell(3, 2)
            .edges()
            .into_iter()
            .chain(cell(2, 2).edges())
            .filter(|edge| !game.state.players[0].farm.fences().contains(edge))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    };
    assert!(matches!(&second, FarmPlan::Fence { edges } if edges.len() == 6));
    let command = farm_command(second);
    assert!(
        game.legal_actions().contains(&command),
        "the three saved additional fences extend the free stable pasture to a separate one-cell pasture"
    );
    apply(&mut game, command);
    until(&mut game, |game| source_ready(game, CardId::Stableman));
    choose_source(&mut game, CardId::Stableman);
    until(&mut game, grant_ready);
    apply(
        &mut game,
        farm_command(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(2, 2)],
        }),
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.fences().len(), 10);
    assert_eq!(game.state.players[0].farm.pastures().len(), 3);
    assert_eq!(game.state.players[0].farm.stables().len(), 2);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: hedge_activation
        }),
        1
    );
    let overseer_activation = game
        .state
        .card_table
        .activation(CardId::FenceOverseer)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: overseer_activation
        }),
        1
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
}

fn discount_fixture(extra: CardId, wood: u32, space: &str) -> (Game, State) {
    let mut game = Game::new(7, 0).unwrap();
    let ids = vec![CardId::HedgeKeeper, extra];
    game.state.card_table = CardTable::new([ids.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for id in ids {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                id,
                &goods(&[(Good::Food, 100), (Good::Wood, 10)]),
                cards::CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory = goods(&[(Good::Wood, wood)]);
    crate::schedule_round_space_for_test(&mut game, space);
    if space == "renovate_then_fences" {
        game.state.players[0].inventory.insert(Good::Clay, 2);
        game.state.players[0].inventory.insert(Good::Reed, 1);
    }
    if !game.state.spaces.iter().any(|action| action.id == space) {
        game.state.spaces.push(round_space(space));
    }
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    (game, before)
}

#[test]
fn k_fence_overseer_hedge_decline_composes_with_wood_carver_and_survives_restart() {
    let (mut game, before) = discount_fixture(CardId::WoodCarver, 3, "fences");
    let mut input = serde_json::to_value(farm_command(FarmPlan::Fence {
        edges: cell(4, 2).edges().to_vec(),
    }))
    .unwrap();
    input["decline_hedge_keeper"] = serde_json::json!(true);
    input["wood_carver"] = serde_json::json!({"kind":"fences"});
    let command: Command = serde_json::from_value(input).unwrap();
    assert!(game.legal_actions().contains(&command));
    let outcome = game.apply("decline-hedge-carver", command.clone()).unwrap();
    assert_eq!(
        game.apply("decline-hedge-carver", command).unwrap(),
        outcome
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for current in [&mut game, &mut saved] {
        until(current, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(current.state.players[0].farm.fences().len(), 4);
        assert_eq!(current.state.players[0].inventory.get(&Good::Wood), None);
        let hedge = current
            .state
            .card_table
            .activation(CardId::HedgeKeeper)
            .unwrap()
            .event_id;
        let carver = current
            .state
            .card_table
            .activation(CardId::WoodCarver)
            .unwrap()
            .event_id;
        assert_eq!(
            current.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: hedge
            }),
            0
        );
        assert!(
            current.source_used_in_round(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: carver
            })
        );
    }
    assert_eq!(game, saved);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn k_fence_overseer_hedge_decline_preserves_sawhorse_ordinal_discount() {
    let (mut game, _) = discount_fixture(CardId::Sawhorse, 3, "fences");
    let mut input = serde_json::to_value(farm_command(FarmPlan::Fence {
        edges: cell(4, 2).edges().to_vec(),
    }))
    .unwrap();
    input["decline_hedge_keeper"] = serde_json::json!(true);
    let command: Command = serde_json::from_value(input).unwrap();
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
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
        0
    );
    assert_eq!(game.state.players[0].farm.fences().len(), 4);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
}

#[test]
fn k_fence_overseer_hedge_decline_remains_selectable_after_compound_renovation() {
    let (mut game, before) = discount_fixture(CardId::WoodCarver, 3, "renovate_then_fences");
    let renovate = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Renovate { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, renovate);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.players[0].farm.material() == crate::farm::HouseMaterial::Clay
    });
    let mut input = serde_json::to_value(farm_command(FarmPlan::Fence {
        edges: cell(4, 2).edges().to_vec(),
    }))
    .unwrap();
    input["decline_hedge_keeper"] = serde_json::json!(true);
    input["wood_carver"] = serde_json::json!({"kind":"fences"});
    let command: Command = serde_json::from_value(input).unwrap();
    assert!(
        game.legal_actions().contains(&command),
        "renovation must preserve the selected fence discount policy"
    );
    apply(&mut game, command);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for current in [&mut game, &mut saved] {
        until(current, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(
            current.state.players[0].farm.material(),
            crate::farm::HouseMaterial::Clay
        );
        assert_eq!(current.state.players[0].farm.fences().len(), 4);
        assert_eq!(current.state.players[0].inventory.get(&Good::Wood), None);
        let hedge = current
            .state
            .card_table
            .activation(CardId::HedgeKeeper)
            .unwrap()
            .event_id;
        let carver = current
            .state
            .card_table
            .activation(CardId::WoodCarver)
            .unwrap()
            .event_id;
        assert_eq!(
            current.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: hedge
            }),
            0
        );
        assert!(
            current.source_used_in_round(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: carver
            })
        );
    }
    assert_eq!(game, saved);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
