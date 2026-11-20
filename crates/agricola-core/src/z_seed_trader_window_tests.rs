//! Finite crop purchases remain available at settled points before play ends.
use super::*;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("z-seed-window-{}", game.ledger.len()),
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
    panic!("bounded Seed Trader continuation did not settle");
}

fn work_end(round: u8, winterer: bool) -> Game {
    work_end_with_cards(round, if winterer { &[CardId::Winterer] } else { &[] })
}

fn work_end_with_cards(round: u8, extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut owned = vec![CardId::SeedTrader];
    owned.extend_from_slice(extra);
    game.state.card_table =
        card_table::CardTable::new([owned.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 20)]);
        player.workers.fill(Some("forest".into()));
    }
    for card in owned {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                Some(0),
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

fn purchase(game: &Game, ability_index: u16) -> Option<Command> {
    game.during_ability_sources()
        .into_iter()
        .find(|&(owner, card, key)| {
            owner == 0
                && card == CardId::SeedTrader
                && matches!(key, BoundaryKey::Ability { ability_index: index, .. } if index == ability_index)
        })
        .map(|(player, _, key)| Command::ChooseEffect { player, key })
}

fn buy_grain(game: &mut Game) {
    let food = game.state.players[0].inventory[&Good::Food];
    let grain = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);
    let command = purchase(game, 0).expect("a settled current-round point must offer Seed Trader");
    assert!(game.legal_actions().contains(&command));
    apply(game, command);
    settle(game, |game| {
        game.state.players[0].inventory.get(&Good::Grain) == Some(&(grain + 1))
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 2);
    assert_eq!(
        game.card_stock_observations()
            .into_iter()
            .find(|stock| stock.card == CardId::SeedTrader)
            .unwrap()
            .goods
            .iter()
            .filter(|&&good| good == Good::Grain)
            .count(),
        1
    );
}

#[test]
fn z_seed_trader_can_buy_after_the_final_work_phase() {
    let mut game = work_end(14, false);
    let workers = game.state.players[0].workers.clone();
    let spaces = game.state.spaces.clone();
    buy_grain(&mut game);
    assert_eq!(game.state.round, 14);
    assert_eq!(game.state.players[0].workers, workers);
    assert_eq!(game.state.spaces, spaces);
}

#[test]
fn z_seed_trader_can_buy_while_an_ordinary_farm_choice_waits() {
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
    buy_grain(&mut game);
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
fn z_seed_trader_cannot_reopen_play_in_a_final_scoring_card_window() {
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
    assert!(game.state.players[0].inventory[&Good::Food] >= 3);
    assert!(purchase(&game, 0).is_none() && purchase(&game, 1).is_none());
    let activation = game
        .state
        .card_table
        .activation(CardId::SeedTrader)
        .unwrap()
        .event_id;
    let before = game.clone();
    assert!(
        game.apply(
            "seed-after-harvest",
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
fn z_seed_trader_can_buy_after_the_last_feeding_body() {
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
        settle(&mut game, |game| {
            game.state.lifecycle_trace.iter().any(|event| {
                event.actor == Some(0)
                    && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
            })
        });
        assert!(game.feeding_observation().is_none());
        assert!(game.breeding_observation().is_none());
        buy_grain(&mut game);
        assert_eq!(game.state.round, round);
    }
}

#[test]
fn z_seed_trader_does_not_interrupt_an_accepted_feeding_payment() {
    let mut game = work_end(4, false);
    game.state.round_starting_player = 1;
    settle(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feed| feed.player == 0)
    });
    let feed = game.feeding_observation().unwrap();
    let stale_purchase =
        purchase(&game, 0).expect("purchase is available before feeding is accepted");
    apply(
        &mut game,
        Command::Feed {
            player: 0,
            food: feed.required,
        },
    );
    for index in 0..30 {
        if game.state.lifecycle_trace.iter().any(|event| {
            event.actor == Some(0) && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
        }) {
            return;
        }
        assert!(purchase(&game, 0).is_none());
        let before = game.clone();
        assert!(
            game.apply(
                &format!("seed-accepted-feed-{index}"),
                stale_purchase.clone()
            )
            .is_err()
        );
        assert_eq!(game, before);
        apply(&mut game, Command::Advance);
    }
    panic!("accepted feeding did not settle");
}

#[test]
fn z_seed_trader_can_buy_after_the_last_winterer_receipt_before_final_harvest_closes() {
    let mut game = work_end(14, true);
    settle(&mut game, |game| {
        game.timing_observation().is_some_and(|window| {
            window.operation.target == "harvest" && window.boundary == Boundary::End
        })
    });
    let window = game.timing_observation().unwrap();
    let frame = window.frame_id;
    let key = window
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
    assert!(purchase(&declined, 0).is_none());
    assert!(
        !declined.state.players[0]
            .inventory
            .contains_key(&Good::Grain)
    );
    buy_grain(&mut game);
    settle(&mut game, |game| game.state.phase == Phase::GameComplete);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert!(purchase(&game, 0).is_none());
}
