use super::*;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("dance-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn next_command(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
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
    }
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..500 {
        if stop(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!("Dance Instructor interaction did not reach its expected boundary");
}

fn fixture(hands: [Vec<CardId>; PLAYER_COUNT]) -> Game {
    let mut game = Game::new(119_334, 0).unwrap();
    drive(&mut game, |game| {
        game.state.lifecycle.is_empty() && game.state.pending.is_none()
    });
    game.state.card_table = CardTable::new(hands).unwrap();
    for actor in &mut game.state.players {
        actor.inventory = goods(&[
            (Good::Food, 100),
            (Good::Wood, 100),
            (Good::Clay, 100),
            (Good::Reed, 100),
        ]);
    }
    game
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

fn action_choice(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
}

fn choose_card(player: usize, card: CardId) -> Command {
    Command::ChooseCard {
        player,
        card,
        cost: CostChoice::Resources,
    }
}

#[test]
fn z_dance_interaction_random_student_replays_returned_card_with_all_before_receipts() {
    let mut game = fixture([
        vec![
            CardId::PerpetualStudent,
            CardId::Patron,
            CardId::Cook,
            CardId::Bookshelf,
            CardId::WritingDesk,
            CardId::DanceInstructor,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    for card in [
        CardId::PerpetualStudent,
        CardId::Patron,
        CardId::Cook,
        CardId::Bookshelf,
        CardId::WritingDesk,
    ] {
        activate(&mut game, 0, card);
    }
    game.state.players[0].inventory.clear();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    drive(&mut game, action_choice);
    for (fee, food_before_payment) in [(1, 12), (2, 23)] {
        assert!(
            game.legal_actions()
                .contains(&Command::ChooseRandomOccupation {
                    player: 0,
                    cost: cards::CostChoice::Resources
                })
        );
        apply(
            &mut game,
            Command::ChooseRandomOccupation {
                player: 0,
                cost: cards::CostChoice::Resources,
            },
        );
        drive(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
        });
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food),
            Some(&food_before_payment)
        );
        assert!(
            game.state
                .card_table
                .activation(CardId::DanceInstructor)
                .is_none()
        );
        let pending = game.state.pending.as_ref().unwrap();
        assert_eq!(
            pending.card_play.as_ref().unwrap().quote().pay[&Good::Food],
            fee
        );
        apply(&mut game, Command::Advance);
        drive(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardAfter)
        });
        assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 3);
        assert!(
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::DanceInstructor)
        );
        assert!(
            game.state
                .card_table
                .activation(CardId::DanceInstructor)
                .is_none()
        );
        if fee == 1 {
            drive(&mut game, |game| {
                game.timing_observation().is_some_and(|timing| {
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
            drive(&mut game, action_choice);
        }
    }
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&21));
    assert_eq!(game.state.players[0].begging, 0);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary == Some(Boundary::After)
                    && matches!(
                        event.result,
                        Some(LifecycleResult::RandomOccupation {
                            drawn: CardId::DanceInstructor,
                            ..
                        })
                    )
            })
            .count(),
        2
    );
    let receipts = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| {
            if let Some(LifecycleResult::SelfBeforePaymentReceipt {
                source,
                goods: received,
                ..
            }) = &event.result
            {
                assert_eq!(received, &goods(&[(Good::Food, 4)]));
                Some(source.card_play_event_id)
            } else {
                None
            }
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(receipts.len(), 2);
}

#[test]
fn z_dance_interaction_educator_prefunds_each_play_and_return_keeps_three_food_fee() {
    let mut game = fixture([
        vec![CardId::Educator, CardId::Patron, CardId::DanceInstructor],
        vec![
            CardId::Tanner,
            CardId::BasinMaker,
            CardId::WritingDesk,
            CardId::Woodcutter,
            CardId::Cook,
        ],
        vec![],
        vec![],
        vec![],
    ]);
    for card in [CardId::Educator, CardId::Patron] {
        activate(&mut game, 0, card);
    }
    for card in [CardId::Tanner, CardId::BasinMaker, CardId::WritingDesk] {
        activate(&mut game, 1, card);
    }
    game.state.players[0].inventory.clear();
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "occupation".into(),
        },
    );
    drive(&mut game, action_choice);
    apply(&mut game, choose_card(1, CardId::Woodcutter));
    let mut fees = Vec::new();
    for _ in 0..600 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command = if let Some(timing) = game.timing_observation() {
            if let Some(choice) = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::Educator)
            {
                let TimingEffect::GrantAction {
                    action:
                        cards::GrantedAction::PlayCard {
                            occupation_food_cost,
                            ..
                        },
                } = choice.effect
                else {
                    panic!("Educator occupation grant")
                };
                fees.push(occupation_food_cost);
                Command::ChooseEffect {
                    player: 0,
                    key: choice.key,
                }
            } else if let Some(choice) = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::WritingDesk)
            {
                Command::ChooseEffect {
                    player: 1,
                    key: choice.key,
                }
            } else {
                next_command(&game)
            }
        } else if action_choice(&game) {
            let player = game.state.pending.as_ref().unwrap().player;
            if player == 0 {
                assert!(
                    game.card_choices(0)
                        .contains(&choose_card(0, CardId::DanceInstructor))
                );
                choose_card(0, CardId::DanceInstructor)
            } else {
                assert_eq!(player, 1);
                choose_card(1, CardId::Cook)
            }
        } else {
            next_command(&game)
        };
        apply(&mut game, command);
    }
    assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
    assert_eq!(fees, vec![3, 3]);
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    assert_eq!(game.state.card_table.occupation_count(1).unwrap(), 4);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&6));
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::DanceInstructor)
    );
    let plays = game
        .state
        .trace
        .iter()
        .filter_map(|event| {
            (event.stage == Stage::CardAfter && event.actor == 0)
                .then_some(event.card.as_ref())
                .flatten()
        })
        .collect::<Vec<_>>();
    assert_eq!(plays.len(), 2);
    assert!(plays.iter().all(|fact| fact.card == CardId::DanceInstructor
        && fact.payment.get(&Good::Food) == Some(&3)
        && fact.result.as_ref().unwrap().returned_to_own_hand));
}
