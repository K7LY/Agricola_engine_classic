use super::*;
use crate::worker_availability::{GuestPlacementTiming, GuestUseDecision, WorkerAvailability};
#[test]
fn cz_bagpiper_printed_definition_and_food_execute() {
    let id = CardId::try_from(107008).unwrap();
    let card = cards::card(id).expect("Bagpiper executes");
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(cards::metadata(id).min_players, Some(3));
    assert!(cards::on_play(id,1).unwrap().iter().any(|effect|matches!(effect,cards::Effect::Receive {goods,..} if *goods==super::goods(&[(Good::Food,2)]))));
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("bagpiper-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |c| Command::ChooseEffect {
                    player: timing.player,
                    key: c.key,
                },
            )
    } else if game
        .state
        .pending
        .as_ref()
        .is_some_and(|pending| pending.stage == Stage::Handoff)
    {
        Command::Advance
    } else {
        let legal = game.legal_actions();
        ["day_laborer", "fishing", "reed_bank", "clay_pit", "p5_wood_4", "grain_seeds", "p5_clay_3", "forest", "p5_reed_stone_wood", "vegetable", "stone_1", "stone_2", "sheep", "wild_boar", "cattle", "plow_field"]
            .into_iter().find_map(|space| legal.iter().find(|command| matches!(command, Command::Place { space: actual, .. } if actual == space)))
            .cloned().unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
    };
    apply(game, command);
}
#[track_caller]
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..2_000 {
        if condition(game) {
            return;
        }
        progress(game);
    }
    panic!(
        "Bagpiper boundary: round {}, phase {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}
fn fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::try_from(107008).unwrap()];
    game.state.card_table = CardTable::new(hands).unwrap();
    game
}
fn play(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card: CardId::try_from(107008).unwrap(),
            cost: cards::CostChoice::Resources,
        },
    );
}
#[test]
fn cz_bagpiper_actual_occupation_family_returns_without_creating_another_turn() {
    let mut game = fixture();
    play(&mut game);
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::Handoff)
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers, vec![None, None]);
    assert!(!game.worker_availability(0, 0).unwrap().is_available());
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    apply(&mut game, Command::Advance);
    assert_eq!(game.state.current_player, Some(1));
    assert!(game.worker_availability(0, 0).unwrap().is_available());
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::WorkerPlaceBody)
            .count(),
        1
    );
}

#[test]
fn cz_bagpiper_return_body_is_source_bound_saved_retryable_and_undoable() {
    let mut game = fixture();
    let before = game.state.clone();
    play(&mut game);
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::ReturnPlayingWorker { .. }
                )
        })
    });
    assert_eq!(
        food_receipts(&game),
        1,
        "normal food receipt completes before worker return"
    );
    let original_trace = game.state.trace.clone();
    for fault in 0..9 {
        let mut stale = game.clone();
        match fault {
            0 => {
                let activation = stale
                    .state
                    .card_table
                    .activation(CardId::Bagpiper)
                    .unwrap()
                    .event_id;
                let cause = stale.allocate_id().unwrap();
                stale
                    .state
                    .card_table
                    .deactivate_occupation(0, CardId::Bagpiper, activation, cause)
                    .unwrap();
            }
            1 => stale.state.players[0].workers[0] = Some("forest".into()),
            2 => stale.state.pending = None,
            3 => stale.state.pending.as_mut().unwrap().card_event_id = Some(999_999),
            4..=8 => {
                let rounds::LifecycleEffect::ReturnPlayingWorker { returned } =
                    &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                match fault {
                    4 => returned.source.event_id += 10_000,
                    5 => returned.source.owner = 1,
                    6 => returned.work_turn_event_id += 10_000,
                    7 => returned.space = "forest".into(),
                    _ => returned.source.round += 1,
                }
            }
            _ => unreachable!(),
        }
        reject(&mut stale, Command::Advance);
    }
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game
        .apply("actual-family-return", Command::Advance)
        .unwrap();
    assert_eq!(
        game.apply("actual-family-return", Command::Advance)
            .unwrap(),
        receipt
    );
    restored
        .apply("actual-family-return", Command::Advance)
        .unwrap();
    assert_eq!(game, restored);
    assert_eq!(
        game.state.trace, original_trace,
        "return preserves placement, action and last-person facts"
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
fn activate_for(game: &mut Game, player: usize, card: CardId) -> u64 {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &goods(&[
                (Good::Food, 30),
                (Good::Wood, 30),
                (Good::Clay, 30),
                (Good::Stone, 30),
                (Good::Reed, 30),
            ]),
            cards::CostChoice::Resources,
            game.card_play_conditions(player, Some(0)),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(player);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    game.create_card_action_space(player, card, event).unwrap();
    event
}
fn activate(game: &mut Game, card: CardId) -> u64 {
    activate_for(game, 0, card)
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}
fn finish(game: &mut Game) {
    until(game, settled);
}
fn handoff(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::Handoff)
}
fn return_body(game: &Game) -> bool {
    game.state.lifecycle.front().is_some_and(|step| {
        step.event.boundary.is_none()
            && matches!(
                step.effect,
                rounds::LifecycleEffect::ReturnPlayingWorker { .. }
            )
    })
}
fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("invalid-bagpiper", command).is_err());
    assert_eq!(*game, before, "rejected return or reuse must be atomic");
}
fn food_receipts(game: &Game) -> usize {
    game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result,
        Some(LifecycleResult::ImmediateCardReceipt { card: CardId::Bagpiper, from: GoodsSource::GeneralStock, goods, .. }) if *goods == super::goods(&[(Good::Food, 2)]))).count()
}
fn returns(game: &Game) -> usize {
    game.state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(LifecycleResult::PlayingWorkerReturn { .. })
                )
        })
        .count()
}
fn fixture_with(
    hands: [Vec<CardId>; PLAYER_COUNT],
    active: &[(usize, CardId)],
    starting: usize,
) -> Game {
    let mut game = Game::new(7, starting).unwrap();
    game.state.card_table = CardTable::new(hands).unwrap();
    for &(player, card) in active {
        activate_for(&mut game, player, card);
    }
    game
}

fn private_school_fixture(active: &[(usize, CardId)]) -> Game {
    let mut game = fixture_with(
        [
            vec![
                CardId::PrivateSchool,
                CardId::WritingDesk,
                CardId::Woodcutter,
                CardId::ClayMixer,
                CardId::Bagpiper,
                CardId::Cook,
                CardId::Gentleman,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        active,
        0,
    );
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::PrivateSchool,
            &goods(&[(Good::Wood, 3)]),
            CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Wood, 3)]),
            },
            None,
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    game.create_card_action_space(0, CardId::PrivateSchool, event)
        .unwrap();
    game.state.players[0].inventory.insert(Good::Food, 6);
    game
}

fn play_at_private_school(game: &mut Game, card: CardId) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: action_spaces::PRIVATE_SCHOOL_SPACE.into(),
        },
    );
    until(game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseCard { card: available, .. } if *available == card)
        })
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
}

#[test]
fn cz_bagpiper_returns_the_family_from_private_school() {
    let mut game = private_school_fixture(&[]);
    play_at_private_school(&mut game, CardId::Bagpiper);
    until(&mut game, handoff);
    assert_eq!(game.state.players[0].workers[0], None);
    assert_eq!(returns(&game), 1);
    assert!(
        game.placement_permission(
            1,
            WorkerRef::Family { index: 0 },
            action_spaces::PRIVATE_SCHOOL_SPACE
        )
        .is_ok()
    );
}

#[test]
fn private_school_occupation_activates_writing_desk_for_a_second_occupation() {
    let mut game = private_school_fixture(&[
        (0, CardId::Woodcutter),
        (0, CardId::ClayMixer),
        (0, CardId::WritingDesk),
    ]);
    play_at_private_school(&mut game, CardId::Cook);
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WritingDesk)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::WritingDesk)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Gentleman,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Gentleman,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, handoff);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Gentleman)
    );
}
#[test]
fn cz_bagpiper_returned_family_stays_locked_through_real_lasso_and_waltzer_second_turns() {
    for pair in [CardId::Lasso, CardId::Waltzer] {
        let seed = (0..100)
            .find(|&seed| Game::new(seed, 0).unwrap().round_order[0] == "sheep")
            .unwrap();
        let mut game = Game::new(seed, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![CardId::Bagpiper, pair, CardId::CoffeeHouse],
            vec![CardId::Taster],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let activation = activate(&mut game, pair);
        if pair == CardId::Waltzer {
            game.queue_green_action_layout(pair, activation, 0).unwrap();
            until(&mut game, |game| game.state.lifecycle.is_empty());
        }
        activate(&mut game, CardId::CoffeeHouse);
        activate_for(&mut game, 1, CardId::Taster);
        game.state.players[0].inventory.insert(Good::Food, 20);
        game.state.players[1].inventory.insert(Good::Food, 20);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "coffee_house".into(),
            },
        );
        finish(&mut game);
        until(&mut game, |game| {
            game.state.round == 2
                && game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::Taster)
                })
        });
        let timing = game.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Taster)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 1, key });
        until(&mut game, |game| {
            game.state.round == 2 && settled(game) && game.state.current_player == Some(0)
        });
        assert_eq!(game.coffee_priority_player(), Some(0));
        play(&mut game);
        until(&mut game, handoff);
        assert!(matches!(
            game.worker_availability(0, 0).unwrap(),
            WorkerAvailability::ReturnedThisTurn { .. }
        ));
        let second_space = if pair == CardId::Lasso {
            "sheep"
        } else {
            "day_laborer"
        };
        let second = Command::Place {
            player: 0,
            worker: 1,
            space: second_space.into(),
        };
        assert!(
            game.legal_actions().contains(&second),
            "the other actual family may complete {pair:?}"
        );
        apply(&mut game, second);
        assert!(
            matches!(
                game.worker_availability(0, 0).unwrap(),
                WorkerAvailability::ReturnedThisTurn { .. }
            ),
            "{pair:?}: the second placement has a new operation but the same compound turn"
        );
        reject(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "forest".into(),
            },
        );
        until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionUseBefore)
        });
        assert!(matches!(
            game.worker_availability(0, 0).unwrap(),
            WorkerAvailability::ReturnedThisTurn { .. }
        ));
        until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::GoodsTakeBody)
        });
        assert!(matches!(
            game.worker_availability(0, 0).unwrap(),
            WorkerAvailability::ReturnedThisTurn { .. }
        ));
        apply(&mut game, Command::Advance);
        assert!(matches!(
            game.worker_availability(0, 0).unwrap(),
            WorkerAvailability::ReturnedThisTurn { .. }
        ));
        until(&mut game, handoff);
        assert!(matches!(
            game.worker_availability(0, 0).unwrap(),
            WorkerAvailability::ReturnedThisTurn { .. }
        ));
        finish(&mut game);
        assert_eq!(game.state.current_player, Some(1));
        assert_eq!(game.early_work_turn_player(), Some(1));
        reject(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "forest".into(),
            },
        );
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: "forest".into(),
            },
        );
        finish(&mut game);
        assert_eq!(game.state.current_player, Some(0));
        assert!(game.worker_availability(0, 0).unwrap().is_available());
        let reuse = Command::Place {
            player: 0,
            worker: 0,
            space: "p5_wood_4".into(),
        };
        assert!(game.legal_actions().contains(&reuse));
        apply(&mut game, reuse);
        finish(&mut game);
        assert_eq!(returns(&game), 1);
        assert_eq!(food_receipts(&game), 1);
    }
}
#[test]
fn cz_bagpiper_normal_paid_e_cz_deal_save_retry_undo_and_public_record() {
    let owner = 0;
    let mut game = (0..1_000)
        .map(|seed| Game::with_decks(seed, owner, vec![Deck::E, Deck::Cz]).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(owner)
                .unwrap()
                .contains(&CardId::Bagpiper)
        })
        .expect("bounded real E+Cz hand contains Bagpiper");
    let before = game.state.clone();
    let food_before = game.state.players[owner]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let fee = game
        .occupation_fee(owner, "p5_occupation_or_family_growth")
        .unwrap();
    assert!(
        fee > 0,
        "the normal occupation play pays its actual action fee"
    );
    apply(
        &mut game,
        Command::Place {
            player: owner,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: owner,
            card: CardId::Bagpiper,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, return_body);
    assert_eq!(
        game.state.players[owner].inventory.get(&Good::Food),
        Some(&(food_before - fee + 2))
    );
    assert_eq!(food_receipts(&game), 1);
    let body = game
        .state
        .trace
        .iter()
        .find(|event| event.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(body.payment, goods(&[(Good::Food, fee)]));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game
        .apply("normal-playing-return", Command::Advance)
        .unwrap();
    assert_eq!(
        game.apply("normal-playing-return", Command::Advance)
            .unwrap(),
        receipt
    );
    restored
        .apply("normal-playing-return", Command::Advance)
        .unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.record(), record);
    assert_eq!(replay.game().state, game.state);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        assert!(
            replay.observe(viewer).unwrap() == live,
            "viewer {viewer}: replayed gameplay observation differs"
        );
    }
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: owner });
    assert_eq!(undone.state, before);
    until(&mut game, |game| {
        settled(game) && game.state.current_player == Some(owner)
    });
    let before_reuse = game.state.clone();
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::Place {
                    player: 0,
                    worker: 0,
                    ..
                }
            )
        })
        .expect("next own turn can reuse the returned family");
    apply(&mut game, command);
    finish(&mut game);
    assert_eq!(returns(&game), 1);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before_reuse);
}
#[test]
fn cz_bagpiper_puppeteer_receives_food_without_borrowing_another_players_worker() {
    let mut game = Game::new(7, 1).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::Bagpiper, CardId::Puppeteer];
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, CardId::Puppeteer);
    let before = game.state.players[0].workers.clone();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(&mut game, Command::ChooseTravelingPlayers { player: 1 });
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Puppeteer)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Puppeteer)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| {
        g.state.pending.as_ref().is_some_and(|p| {
            p.player == 0 && p.stage == Stage::ActionChoice && p.granted_action.is_some()
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Bagpiper,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.player == 1 && p.stage == Stage::Handoff)
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers, before);
    assert_eq!(
        game.state.players[1].workers[0].as_deref(),
        Some("p5_build_room_or_traveling_players")
    );
    assert_eq!(game.state.lifecycle_trace.iter().filter(|event|event.boundary.is_none()&&matches!(&event.result,Some(LifecycleResult::ImmediateCardReceipt {card,goods,..}) if *card==CardId::Bagpiper&&*goods==super::goods(&[(Good::Food,2)]))).count(),1);
    assert!(game.state.lifecycle_trace.iter().all(|event| !matches!(
        &event.result,
        Some(LifecycleResult::PlayingWorkerReturn { .. })
    )));
}

fn choose_card(game: &mut Game, player: usize, card: CardId) {
    let command = Command::ChooseCard {
        player,
        card,
        cost: cards::CostChoice::Resources,
    };
    until(game, |game| game.legal_actions().contains(&command));
    apply(game, command);
}
fn next_own_turn(game: &mut Game) {
    until(game, |game| {
        settled(game) && game.state.current_player == Some(0)
    });
}

#[test]
fn cz_bagpiper_actual_student_random_occupation_returns_the_actual_family() {
    let mut game = fixture_with(
        [
            vec![CardId::PerpetualStudent, CardId::Bagpiper],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::PerpetualStudent)],
        0,
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let command = Command::ChooseRandomOccupation {
        player: 0,
        cost: cards::CostChoice::Resources,
    };
    until(&mut game, |game| game.legal_actions().contains(&command));
    apply(&mut game, command);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Bagpiper)
    );
    assert_eq!(game.state.players[0].workers, vec![None, None]);
    assert_eq!(food_receipts(&game), 1);
    assert_eq!(returns(&game), 1);
}

#[test]
fn cz_bagpiper_therapist_final_card_controls_food_and_the_real_family_return() {
    for (original, selected) in [
        (CardId::Cook, CardId::Bagpiper),
        (CardId::Bagpiper, CardId::Cook),
    ] {
        let mut game = fixture_with(
            [
                vec![CardId::Bagpiper, CardId::Cook],
                vec![CardId::Therapist],
                vec![],
                vec![],
                vec![],
            ],
            &[(1, CardId::Therapist)],
            0,
        );
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        choose_card(&mut game, 0, original);
        until(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Therapist)
            })
        });
        let timing = game.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Therapist)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 1, key });
        choose_card(&mut game, 0, selected);
        finish(&mut game);
        assert!(game.state.card_table.owned(0).unwrap().contains(&selected));
        assert_eq!(
            food_receipts(&game),
            usize::from(selected == CardId::Bagpiper)
        );
        assert_eq!(returns(&game), usize::from(selected == CardId::Bagpiper));
        assert_eq!(
            game.state.players[0].workers[0].is_none(),
            selected == CardId::Bagpiper
        );
    }
}

#[test]
fn cz_bagpiper_schoolhouse_and_governor_children_receive_food_without_returning_the_parent_family()
{
    let mut school = fixture_with(
        [
            vec![CardId::Schoolhouse, CardId::Bagpiper],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Schoolhouse)],
        0,
    );
    apply(
        &mut school,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut school, |game| {
        game.legal_actions()
            .contains(&Command::UseSchoolhouse { player: 0 })
    });
    apply(&mut school, Command::UseSchoolhouse { player: 0 });
    choose_card(&mut school, 0, CardId::Bagpiper);
    finish(&mut school);
    assert_eq!(
        school.state.players[0].workers[0].as_deref(),
        Some("starting_player")
    );
    assert_eq!(food_receipts(&school), 1);
    assert_eq!(returns(&school), 0);

    let mut governor = Game::new(7, 0).unwrap();
    governor.state.card_table = CardTable::from_deal(setup::DealtCards {
        hands: [vec![CardId::Governor], vec![], vec![], vec![], vec![]],
        remaining_occupations: vec![CardId::Bagpiper, CardId::Academic],
    })
    .unwrap();
    apply(
        &mut governor,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    choose_card(&mut governor, 0, CardId::Governor);
    until(&mut governor, |game| game.governor_keep_choices().is_some());
    apply(
        &mut governor,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Keep {
                positions: vec![0, 1],
            },
        },
    );
    until(&mut governor, |game| {
        game.legal_actions().contains(&Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Play {
                position: 0,
                cost: cards::CostChoice::Resources,
            },
        })
    });
    apply(
        &mut governor,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Play {
                position: 0,
                cost: cards::CostChoice::Resources,
            },
        },
    );
    finish(&mut governor);
    assert_eq!(
        governor.state.players[0].workers[0].as_deref(),
        Some("occupation")
    );
    assert_eq!(food_receipts(&governor), 1);
    assert_eq!(returns(&governor), 0);
}

#[test]
fn cz_bagpiper_guest_and_real_reed_hut_resident_receive_food_without_returning() {
    let mut guest = fixture();
    guest.state.players[0].guest_workers.push(GuestWorker {
        timing: GuestPlacementTiming::Ordinary,
        use_decision: GuestUseDecision::Accepted,
        round: 1,
        space: None,
    });
    apply(
        &mut guest,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "occupation".into(),
        },
    );
    choose_card(&mut guest, 0, CardId::Bagpiper);
    finish(&mut guest);
    assert_eq!(
        guest.state.players[0].guest_workers[0].space.as_deref(),
        Some("occupation")
    );
    assert_eq!(food_receipts(&guest), 1);
    assert_eq!(returns(&guest), 0);

    let mut reed = fixture_with(
        [
            vec![CardId::ReedHut, CardId::Bagpiper],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[],
        0,
    );
    reed.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Reed, 4), (Good::Food, 5)]);
    apply(
        &mut reed,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    choose_card(&mut reed, 0, CardId::ReedHut);
    finish(&mut reed);
    next_own_turn(&mut reed);
    let ordinary = reed.legal_actions().into_iter().find(|command| matches!(command, Command::Place { worker: 1, space, .. } if space != "occupation" && space != "p5_occupation_or_family_growth")).unwrap();
    apply(&mut reed, ordinary);
    finish(&mut reed);
    next_own_turn(&mut reed);
    apply(
        &mut reed,
        Command::PlaceReedHut {
            player: 0,
            space: "occupation".into(),
        },
    );
    choose_card(&mut reed, 0, CardId::Bagpiper);
    finish(&mut reed);
    assert_eq!(
        reed.state.players[0]
            .reed_hut_resident
            .as_ref()
            .unwrap()
            .space
            .as_deref(),
        Some("occupation")
    );
    assert_eq!(food_receipts(&reed), 1);
    assert_eq!(returns(&reed), 0);
}

#[test]
fn cz_bagpiper_educator_child_does_not_borrow_the_foreign_occupation_worker() {
    let mut game = fixture_with(
        [
            vec![CardId::Educator, CardId::Bagpiper],
            vec![CardId::Cook],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Educator)],
        1,
    );
    game.state.players[0].inventory.insert(Good::Food, 20);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "occupation".into(),
        },
    );
    choose_card(&mut game, 1, CardId::Cook);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Educator)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Educator)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    choose_card(&mut game, 0, CardId::Bagpiper);
    finish(&mut game);
    assert_eq!(game.state.players[0].workers, vec![None, None]);
    assert_eq!(
        game.state.players[1].workers[0].as_deref(),
        Some("occupation")
    );
    assert_eq!(food_receipts(&game), 1);
    assert_eq!(returns(&game), 0);
}

#[test]
fn cz_bagpiper_actual_round14_work_counts_distinct_people_and_church_warden_scores_them_once() {
    for use_guest in [false, true] {
        let mut game = fixture_with(
            [
                vec![
                    CardId::Bagpiper,
                    CardId::ChurchWarden,
                    CardId::FamilySingers,
                    CardId::Robber,
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            &[
                (0, CardId::ChurchWarden),
                (0, CardId::FamilySingers),
                (0, CardId::Robber),
            ],
            0,
        );
        game.state.round = 14;
        for id in game.round_order.clone() {
            if !game.state.spaces.iter().any(|space| space.id == id) {
                game.state.spaces.push(round_space(&id));
            }
        }
        for _ in 0..3 {
            let room = game.state.players[0].farm.legal_room_cells()[0];
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(farm::FarmPlan::Build {
                    rooms: vec![room],
                    stables: vec![],
                })
                .unwrap()
                .0;
        }
        game.state.players[0].workers.resize(4, None);
        for player in &mut game.state.players {
            player.inventory.insert(Good::Food, 50);
        }
        if use_guest {
            game.state.players[0].guest_workers.push(GuestWorker {
                timing: GuestPlacementTiming::Ordinary,
                use_decision: GuestUseDecision::Accepted,
                round: 14,
                space: None,
            });
        }
        let skip = game.skip_work_turn_choices(0).into_iter().next().unwrap();
        apply(&mut game, skip);
        finish(&mut game);
        next_own_turn(&mut game);
        play(&mut game);
        finish(&mut game);
        next_own_turn(&mut game);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "p5_occupation_or_family_growth".into(),
            },
        );
        until(&mut game, |game| {
            game.legal_actions()
                .contains(&Command::ChooseFamilyGrowth { player: 0 })
        });
        apply(&mut game, Command::ChooseFamilyGrowth { player: 0 });
        reject(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Bagpiper,
                cost: cards::CostChoice::Resources,
            },
        );
        apply(
            &mut game,
            Command::ChooseFamilyGrowthDestination {
                player: 0,
                destination: FamilyGrowthDestination::Supply,
            },
        );
        finish(&mut game);
        assert!(game.state.players[0].newborns.contains(&4));
        next_own_turn(&mut game);
        apply(
            &mut game,
            Command::PlacePersonOnCard {
                player: 0,
                worker: WorkerRef::Family { index: 2 },
                card: CardId::FamilySingers,
            },
        );
        finish(&mut game);
        for worker in [0, 3] {
            next_own_turn(&mut game);
            let place = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 0, worker: actual, space, .. } if *actual == worker && !["occupation", "p5_occupation_or_family_growth", "starting_player"].contains(&space.as_str()))).unwrap();
            apply(&mut game, place);
            finish(&mut game);
        }
        if use_guest {
            next_own_turn(&mut game);
            let place = game.legal_actions().into_iter().find(|command| matches!(command, Command::PlaceGuest { player: 0, guest: 0, space } if !["occupation", "p5_occupation_or_family_growth", "starting_player"].contains(&space.as_str()))).unwrap();
            apply(&mut game, place);
            finish(&mut game);
        }
        until(&mut game, |game| {
            game.state.lifecycle_trace.iter().any(|event| {
                event.round == 14
                    && event.operation.target == "work-phase"
                    && event.boundary == Some(Boundary::End)
            })
        });
        let worked = if use_guest { 5 } else { 4 };
        assert_eq!(game.state.work_phase_facts.players[0].worked_people, worked);
        assert_eq!(returns(&game), 1);
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|event| {
                    event.actor == 0
                        && event.stage == Stage::ActionUseEnd
                        && event
                            .action_use
                            .as_ref()
                            .and_then(|action| action.placement)
                            .is_some_and(|placement| {
                                placement.worker == WorkerRef::Family { index: 0 }
                            })
                })
                .count(),
            2
        );
        let with_warden = game.calculate_outcome().scores[0].cards;
        let mut without = game.clone();
        let activation = without
            .state
            .card_table
            .activation(CardId::ChurchWarden)
            .unwrap()
            .event_id;
        let cause = without.allocate_id().unwrap();
        without
            .state
            .card_table
            .deactivate_occupation(0, CardId::ChurchWarden, activation, cause)
            .unwrap();
        assert_eq!(
            with_warden - without.calculate_outcome().scores[0].cards,
            if use_guest { 3 } else { 0 }
        );
    }
}
