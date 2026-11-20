//! A successful growth offers one bounded payment, not one per newborn.
use super::*;
fn id() -> CardId {
    CardId::ChildProdigy
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("o-prodigy-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if stop(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
                .map(|choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: timing.player,
                })
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded growth continuation");
}
fn growth(twins: bool) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
    if twins {
        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "day_laborer".into(),
            },
        );
        until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    }
    let hand = if twins {
        vec![id(), CardId::MotherOfTwins]
    } else {
        vec![id()]
    };
    game.state.card_table =
        card_table::CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            id(),
            &game.state.players[0].inventory,
            cards::CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    if twins {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                CardId::MotherOfTwins,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                game.card_play_conditions(0, Some(0)),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    // Isolate a legal late-round growth using physically received wood.
    game.state.round = 14;
    game.state.current_player = Some(0);
    for player in &mut game.state.players {
        player.workers.fill(None);
    }
    game.state
        .spaces
        .push(round_space("family_growth_without_room"));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_without_room".into(),
        },
    );
    if twins {
        until(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::MotherOfTwins)
            })
        });
        let timing = game.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::MotherOfTwins)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
    }
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == id())
        })
    });
    assert_eq!(
        game.state.players[0].workers.len(),
        if twins { 4 } else { 3 }
    );
    game
}
#[test]
fn o_child_prodigy_has_normal_occupation_cost_and_no_immediate_points() {
    let definition = cards::card(id()).expect("Child Prodigy must execute");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert!(cards::on_play(id(), 1).unwrap().is_empty());
}
#[test]
fn o_child_prodigy_pays_one_or_two_real_wood_for_the_same_earned_points() {
    for amount in [1, 2] {
        let mut game = growth(false);
        let timing = game.timing_observation().unwrap();
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == id())
            .unwrap();
        let command = Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Wood, amount)]),
                goods: Inventory::new(),
            },
        };
        assert!(game.legal_actions().contains(&command));
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let accepted = game.apply("prodigy-points", command.clone()).unwrap();
        restored.apply("prodigy-points", command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(game.apply("prodigy-points", command).unwrap(), accepted);
        assert!(game == once, "retry must leave the game unchanged");
        for candidate in [&mut game, &mut restored] {
            until(candidate, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
        }
        assert!(game == restored, "restored game must resolve identically");
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Wood),
            Some(&(3 - amount))
        );
        assert_eq!(
            earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
            i64::from(amount)
        );
        assert_eq!(game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result,
            Some(LifecycleResult::AbilityConversion { input, output, bonus_points, .. })
                if input == &goods(&[(Good::Wood, amount)]) && output.is_empty() && *bonus_points == amount)).count(), 1);
    }
}
#[test]
fn o_child_prodigy_decline_and_overpayment_leave_wood_and_score_unchanged() {
    let mut game = growth(false);
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == id())
        .unwrap()
        .key;
    let before = game.clone();
    for amount in [0, 3] {
        assert!(
            game.apply(
                &format!("overpay-{amount}"),
                Command::ChooseEffectOption {
                    player: 0,
                    key,
                    option: EffectOption::PayThenReceive {
                        cost: goods(&[(Good::Wood, amount)]),
                        goods: Inventory::new()
                    }
                }
            )
            .is_err()
        );
        assert!(
            game == before,
            "rejected payment must leave the game unchanged"
        );
    }
    apply(&mut game, Command::FinishTiming { player: 0 });
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        0
    );
}

#[test]
fn o_child_prodigy_twins_offer_one_payment_for_one_successful_growth() {
    let mut game = growth(true);
    let timing = game.timing_observation().unwrap();
    assert_eq!(
        timing
            .choices
            .iter()
            .filter(|choice| choice.source_card == id())
            .count(),
        1
    );
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == id())
        .unwrap()
        .key;
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Wood, 2)]),
            goods: Inventory::new(),
        },
    };
    apply(&mut game, command.clone());
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        2
    );
    let before = game.clone();
    assert!(game.apply("second-payment", command).is_err());
    assert!(
        game == before,
        "rejected payment must leave the game unchanged"
    );
}

fn normal_step(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map(|choice| Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    let legal = game.legal_actions();
    legal
        .iter()
        .find(|command| match command {
            Command::Place { space, .. } => game.state.spaces.iter().any(|candidate| {
                candidate.id == *space
                    && (!candidate.refill.is_empty() || !candidate.immediate.is_empty())
            }),
            _ => false,
        })
        .or_else(|| {
            legal
                .iter()
                .find(|command| matches!(command, Command::FinishAction { .. }))
        })
        .cloned()
        .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
}
fn normal_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..800 {
        if stop(game) {
            return;
        }
        let command = normal_step(game);
        apply(game, command);
    }
    panic!("bounded ordinary growth");
}
fn turn(game: &mut Game, round: u8) {
    normal_until(game, |game| {
        game.round() == round
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
}
fn place_normal(game: &mut Game, space: &str) {
    let worker = game.state.players[0]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
}
fn play_normal(game: &mut Game, card: CardId) {
    place_normal(game, "occupation");
    normal_until(game, |game| {
        game.legal_actions().iter().any(|command|
        matches!(command, Command::ChooseCard { card: chosen, .. } if *chosen == card))
    });
    let play = game
        .card_choices_for_card_at(0, "occupation", card)
        .into_iter()
        .next()
        .unwrap();
    apply(game, play);
}
#[test]
fn o_child_prodigy_normal_k_o_deal_lover_growth_save_retry_undo_public_record() {
    let seed = 76;
    let mut game = Game::with_decks(seed, 0, vec![Deck::K, Deck::O]).unwrap();
    assert!(game.state.card_table.hand(0).unwrap().contains(&id()));
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Lover)
    );
    place_normal(&mut game, "forest");
    turn(&mut game, 1);
    play_normal(&mut game, id());
    turn(&mut game, 2);
    place_normal(&mut game, "day_laborer");
    turn(&mut game, 2);
    place_normal(&mut game, "fishing");
    turn(&mut game, 3);
    place_normal(&mut game, "day_laborer");
    turn(&mut game, 3);
    let checkpoint = game.clone();
    play_normal(&mut game, CardId::Lover);
    normal_until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == id())
        })
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == id())
        .unwrap()
        .key;
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Wood, 2)]),
            goods: Inventory::new(),
        },
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = game.apply("normal-child-points", command.clone()).unwrap();
    restored
        .apply("normal-child-points", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-child-points", command).unwrap(),
        accepted
    );
    assert!(game == once, "retry must leave the game unchanged");
    for candidate in [&mut game, &mut restored] {
        normal_until(candidate, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
    }
    assert!(game == restored, "restored game must resolve identically");
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        2
    );
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "replay must reproduce state"
    );
    assert!(
        replay.record() == record,
        "replay must reproduce public record"
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == checkpoint.state,
        "undo must restore checkpoint state"
    );
    assert!(
        restored.record() == checkpoint.record(),
        "undo must restore checkpoint record"
    );
}
