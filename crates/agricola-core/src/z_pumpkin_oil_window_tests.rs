//! Crop storage remains available at settled boundaries of the current round.
use super::*;
use crate::farm::{CellId, Crop, FarmPlan, Planting};

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("z-oil-window-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settle(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if stop(game) {
            return;
        }
        let command = if let Some(window) = game.timing_observation() {
            window
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
                .map(|choice| Command::ChooseEffect {
                    player: window.player,
                    key: choice.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: window.player,
                })
        } else if let Some(feed) = game.feeding_observation() {
            Command::Feed {
                player: feed.player,
                food: feed.required.min(feed.available_food),
            }
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded Pumpkin Oil continuation did not settle");
}

fn work_end(round: u8, winterer: bool) -> Game {
    work_end_with_cards(round, if winterer { &[CardId::Winterer] } else { &[] })
}

fn work_end_with_cards(round: u8, extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut owned = vec![CardId::PumpkinOil];
    owned.extend_from_slice(extra);
    game.state.card_table =
        card_table::CardTable::new([owned.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 20)]);
        player.workers.fill(Some("forest".into()));
    }
    game.state.players[0].inventory.insert(Good::Vegetable, 2);
    let cell = CellId::new(4, 2).unwrap();
    let (farm, _) = game.state.players[0]
        .farm
        .plan(FarmPlan::Plow {
            cells: vec![cell],
            source: PlowSource::Ordinary,
        })
        .unwrap();
    let (farm, seed) = farm
        .plan(FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell.into(),
                crop: Crop::Vegetable,
            }],
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &seed).unwrap();
    game.state.players[0].farm = farm;
    for card in owned {
        let conditions = game.card_play_conditions(
            0,
            (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
        );
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                conditions,
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        let facts = game.card_farm_facts(0);
        game.state
            .card_table
            .commit_play_with_farm(prepared, activation, facts, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    game.state.round = round;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    game
}

fn store(game: &mut Game) {
    let before_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let before_vegetable = game.state.players[0].inventory[&Good::Vegetable];
    let activation = game
        .state
        .card_table
        .activation(CardId::PumpkinOil)
        .unwrap()
        .event_id;
    let before_stored = game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
        activation_event_id: activation,
    });
    let (_, _, key) = game
        .during_ability_sources()
        .into_iter()
        .find(|&(owner, card, _)| owner == 0 && card == CardId::PumpkinOil)
        .expect("a settled current-round boundary must offer Pumpkin Oil storage");
    let command = Command::ChooseEffect { player: 0, key };
    assert!(game.legal_actions().contains(&command));
    apply(game, command);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        before_stored
    );
    settle(game, |game| {
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation,
        }) == before_stored + 1
            && game.state.players[0].inventory.get(&Good::Food) == Some(&(before_food + 3))
    });
    assert_eq!(
        game.stored_crop_goods(0),
        goods(&[(Good::Vegetable, before_stored + 1)])
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Vegetable)
            .copied()
            .unwrap_or(0),
        before_vegetable - 1
    );
}

#[test]
fn z_pumpkin_oil_can_store_after_the_final_work_phase() {
    let mut game = work_end(14, false);
    store(&mut game);
    assert_eq!(game.state.round, 14);
}

#[test]
fn z_pumpkin_oil_can_store_while_an_ordinary_farm_choice_waits() {
    let mut game = work_end(1, false);
    game.state.phase = Phase::Work;
    game.state.current_player = Some(0);
    for player in &mut game.state.players {
        player.workers.fill(None);
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    settle(&mut game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::ActionChoice && game.state.lifecycle.is_empty()
        })
    });
    let action = game.state.pending.as_ref().unwrap().action_event_id;
    let workers = game.state.players[0].workers.clone();
    let spaces = game.state.spaces.clone();
    store(&mut game);
    settle(&mut game, |game| game.state.lifecycle.is_empty());
    assert_eq!(game.state.pending.as_ref().unwrap().action_event_id, action);
    assert_eq!(
        game.state.pending.as_ref().unwrap().stage,
        Stage::ActionChoice
    );
    assert_eq!(game.state.players[0].workers, workers);
    assert_eq!(game.state.spaces, spaces);
}

#[test]
fn z_pumpkin_oil_cannot_reopen_play_in_a_final_scoring_card_window() {
    let mut game = work_end_with_cards(14, &[CardId::HideFarmer]);
    settle(&mut game, |game| {
        game.timing_observation().is_some_and(|window| {
            window
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::HideFarmer)
        })
    });
    assert!(game.state.outcome.is_none());
    assert!(game.state.players[0].inventory[&Good::Vegetable] > 0);
    assert!(
        !game
            .during_ability_sources()
            .iter()
            .any(|(_, card, _)| *card == CardId::PumpkinOil)
    );
    let activation = game
        .state
        .card_table
        .activation(CardId::PumpkinOil)
        .unwrap()
        .event_id;
    let before = game.clone();
    assert!(
        game.apply(
            "oil-after-harvest",
            Command::ChooseEffect {
                player: 0,
                key: BoundaryKey::Ability {
                    instance_id: activation,
                    ability_index: 0
                },
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn z_pumpkin_oil_can_store_after_the_last_feeding_body_but_not_during_accepted_payment() {
    for round in [4, 14] {
        let mut game = work_end(round, false);
        game.state.round_starting_player = 1;
        settle(&mut game, |game| {
            game.feeding_observation()
                .is_some_and(|feed| feed.player == 0)
        });
        let feed = game.feeding_observation().unwrap();
        apply(
            &mut game,
            Command::Feed {
                player: 0,
                food: feed.required,
            },
        );
        for _ in 0..30 {
            if game.state.lifecycle_trace.iter().any(|event| {
                event.actor == Some(0)
                    && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
            }) {
                break;
            }
            assert!(
                !game
                    .during_ability_sources()
                    .iter()
                    .any(|&(_, card, _)| card == CardId::PumpkinOil)
            );
            apply(&mut game, Command::Advance);
        }
        assert!(game.state.lifecycle_trace.iter().any(|event| {
            event.actor == Some(0) && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
        }));
        assert!(game.feeding_observation().is_none());
        assert!(game.breeding_observation().is_none());
        store(&mut game);
        assert_eq!(game.state.round, round);
    }
}

#[test]
fn z_pumpkin_oil_can_store_the_last_winterer_receipt_before_the_final_harvest_closes() {
    let mut game = work_end(14, true);
    settle(&mut game, |game| {
        game.timing_observation().is_some_and(|window| {
            window.operation.target == "harvest" && window.boundary == Boundary::End
        })
    });
    let frame = game.timing_observation().unwrap().frame_id;
    let vegetables = game.state.players[0].inventory[&Good::Vegetable];
    let convert = Command::ConvertRaw {
        player: 0,
        good: Good::Vegetable,
        amount: vegetables,
    };
    assert!(game.legal_actions().contains(&convert));
    apply(&mut game, convert);
    settle(&mut game, |game| {
        game.timing_observation()
            .is_some_and(|window| window.frame_id == frame)
    });
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::Winterer)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    settle(&mut game, |game| {
        game.state.players[0].inventory.get(&Good::Vegetable) == Some(&1)
            && (game.state.timing_frames.is_empty()
                || game
                    .timing_observation()
                    .is_some_and(|window| window.frame_id == frame))
    });
    let mut declined = game.clone();
    let finish = Command::FinishTiming { player: 0 };
    assert!(declined.legal_actions().contains(&finish));
    apply(&mut declined, finish);
    settle(&mut declined, |game| {
        game.state.phase == Phase::GameComplete
    });
    assert_eq!(declined.stored_crop_goods(0), Inventory::new());
    store(&mut game);
    settle(&mut game, |game| game.state.phase == Phase::GameComplete);
    assert_eq!(game.stored_crop_goods(0), goods(&[(Good::Vegetable, 1)]));
}
