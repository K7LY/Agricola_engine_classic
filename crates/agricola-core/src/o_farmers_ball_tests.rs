use super::*;

#[test]
fn o_farmers_ball_printed_cost_prerequisite_and_points() {
    let id = CardId::try_from(105015).unwrap();
    let card = cards::card(id).expect("classic Farmers Ball executes");
    assert_eq!(card.printed_points, 1);
    assert_eq!(card.kind, cards::CardKind::MinorImprovement);
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(
        card.prerequisite,
        cards::Prerequisite::Occupations { minimum: 3 }
    );
}

#[test]
fn o_farmers_ball_source_qualified_choice_is_strict() {
    let request = serde_json::json!({"type":"choose_table_conversion", "player":2,
        "offer":{"opportunity_event_id":99,"source":{"card":"105015","owner":0,
            "activation_event_id":88}}, "accept":false});
    let choice: Command =
        serde_json::from_value(request.clone()).expect("table conversion decision");
    assert_eq!(serde_json::to_value(choice).unwrap(), request);
    let mut unknown = request;
    unknown["offer"]["extra"] = serde_json::json!(1);
    assert!(serde_json::from_value::<Command>(unknown).is_err());
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("ball-{}", game.ledger.len()), command)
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
            .unwrap_or(Command::Advance);
        apply(game, command);
    }
    panic!("bounded table offer continuation");
}

#[test]
fn o_farmers_ball_real_card_body_each_actor_can_convert_pay_or_decline() {
    let mut game = Game::new(9137, 0).unwrap();
    let occupations = [CardId::Baker, CardId::Cook, CardId::WoodCarver];
    let mut hand = occupations.to_vec();
    hand.push(CardId::FarmersBall);
    game.state.card_table = CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
    for id in occupations {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                id,
                &goods(&[(Good::Food, 20)]),
                cards::CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game.state.players[0].inventory = goods(&[(Good::Food, 5)]);
    game.state.players[1].inventory = goods(&[(Good::Grain, 5)]);
    game.state.players[2].inventory = goods(&[(Good::Food, 4)]);
    game.state.players[3].inventory = goods(&[(Good::Food, 8)]);
    game.state.players[4].inventory = goods(&[(Good::Food, 5)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::FarmersBall,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::FarmersBall,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| g.table_conversion_observation().is_some());
    for player in 0..PLAYER_COUNT {
        let offer = game.table_conversion_observation().unwrap();
        assert_eq!(offer.player, player);
        assert_eq!(offer.input, goods(&[(Good::Food, 5)]));
        assert_eq!(offer.bonus_points, 3);
        assert!(
            game.observe((player + 1) % 5)
                .unwrap()
                .legal_actions
                .is_empty()
        );
        if player == 1 {
            assert!(
                !game
                    .legal_actions()
                    .iter()
                    .any(|c| matches!(c, Command::ChooseTableConversion { accept: true, .. }))
            );
            apply(
                &mut game,
                Command::ConvertRaw {
                    player,
                    good: Good::Grain,
                    amount: 5,
                },
            );
            until(&mut game, |g| g.table_conversion_observation().is_some());
        }
        let accept = player == 0 || player == 1;
        if player == 2 {
            let before = game.clone();
            assert!(
                game.apply(
                    "unaffordable-ball",
                    Command::ChooseTableConversion {
                        player,
                        offer: offer.offer,
                        accept: true,
                    }
                )
                .is_err()
            );
            assert!(
                game == before,
                "unaffordable offer must not mutate the game"
            );
        }
        let command = Command::ChooseTableConversion {
            player,
            offer: offer.offer,
            accept,
        };
        let decision = game.record_decision(&command).unwrap().unwrap();
        assert_eq!(decision.resolve(&game).unwrap(), command);
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let key = format!("ball-choice-{player}");
        let result = game.apply(&key, command.clone()).unwrap();
        assert_eq!(game.apply(&key, command.clone()).unwrap(), result);
        assert_eq!(saved.apply(&key, command).unwrap(), result);
        assert!(
            game == saved,
            "save must preserve the table offer continuation"
        );
        if player < 4 {
            until(&mut game, |g| {
                g.table_conversion_observation()
                    .is_some_and(|o| o.player == player + 1)
            });
        }
    }
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    for payment in game.state.lifecycle_trace.iter().filter(|event| {
        event.boundary.is_none()
            && matches!(event.result, Some(LifecycleResult::TableConversion { .. }))
    }) {
        let opportunity = payment
            .operation
            .parent_event_id
            .expect("payment belongs to its offer");
        let offer = game
            .state
            .lifecycle_trace
            .iter()
            .find(|event| {
                event.operation.event_id == opportunity
                    && event.operation.target == "table-conversion-offer"
                    && event.actor == payment.actor
            })
            .expect("accepted offer remains in the trace as the payment parent");
        let Some(LifecycleResult::TableConversion { source, .. }) = payment.result.as_ref() else {
            unreachable!()
        };
        assert_eq!(
            offer.operation.parent_event_id,
            Some(source.activation_event_id)
        );
        assert_eq!(source.card, CardId::FarmersBall);
        assert_eq!(source.owner, 0);
        assert!(
            game.state.trace.iter().any(|event| {
                event.stage == Stage::CardBody
                    && event.actor == source.owner
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.event_id == source.activation_event_id)
            }),
            "the printed card-play Body is the source ancestor"
        );
        assert!(
            offer.result.is_none(),
            "accepting an offer alone awards no points"
        );
        assert!(matches!(&offer.subject,
            Some(LifecycleSubject::TableConversion { source: offered, input, output })
                if offered == source && input == &goods(&[(Good::Food, 5)]) && output.is_empty()));
    }
    assert_eq!(
        (0..5)
            .map(|player| earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                player
            ))
            .collect::<Vec<_>>(),
        vec![3, 3, 0, 0, 0]
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert_eq!(game.state.players[1].inventory, Inventory::new());
    assert_eq!(game.state.players[2].inventory, goods(&[(Good::Food, 4)]));
    assert_eq!(game.state.players[3].inventory, goods(&[(Good::Food, 8)]));
    assert_eq!(game.state.players[4].inventory, goods(&[(Good::Food, 5)]));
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
                    && candidate.id != "day_laborer"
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
    for _ in 0..700 {
        if stop(game) {
            return;
        }
        let command = normal_step(game);
        apply(game, command);
    }
    panic!("bounded ordinary ball");
}
fn turn(game: &mut Game, round: u8) {
    normal_until(game, |g| {
        g.round() == round
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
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

#[test]
fn o_farmers_ball_normal_e_o_deal_public_record_and_undo() {
    let mut game = Game::with_decks(3, 0, vec![Deck::E, Deck::O]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::FarmersBall)
    );
    for (round, id) in [
        CardId::MasterBrewer,
        CardId::ClaySeller,
        CardId::CattleWhisperer,
    ]
    .into_iter()
    .enumerate()
    {
        let round = round as u8 + 1;
        turn(&mut game, round);
        place_normal(&mut game, "occupation");
        normal_until(&mut game, |g| {
            g.legal_actions()
                .iter()
                .any(|c| matches!(c,Command::ChooseCard{card,..}if *card==id))
        });
        let command = game
            .card_choices_for_card_at(0, "occupation", id)
            .into_iter()
            .next()
            .unwrap();
        apply(&mut game, command);
        turn(&mut game, round);
        place_normal(&mut game, "day_laborer");
    }
    turn(&mut game, 4);
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 3);
    let checkpoint = game.clone();
    place_normal(&mut game, "starting_player");
    normal_until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::FarmersBall,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::FarmersBall,
            cost: cards::CostChoice::Resources,
        },
    );
    normal_until(&mut game, |g| g.table_conversion_observation().is_some());
    let offer = game.table_conversion_observation().unwrap();
    assert_eq!(offer.player, 0);
    let food = game.state.players[0].inventory[&Good::Food];
    assert!(food >= 5);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::ChooseTableConversion {
        player: 0,
        offer: offer.offer,
        accept: true,
    };
    let accepted = game.apply("normal-ball-payment", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-ball-payment", command.clone()).unwrap(),
        accepted
    );
    restored.apply("normal-ball-payment", command).unwrap();
    for candidate in [&mut game, &mut restored] {
        normal_until(candidate, |g| {
            g.table_conversion_observation()
                .is_some_and(|o| o.player == 1)
        });
        assert_eq!(
            candidate.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            food - 5
        );
    }
    assert!(
        game == restored,
        "restored payment must produce the same game"
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == checkpoint.state,
        "owner Undo restores the original card-play attempt"
    );
    assert!(
        restored.record() == checkpoint.record(),
        "owner Undo removes the card play from the record"
    );
    for player in 1..5 {
        let offer = game.table_conversion_observation().unwrap();
        assert_eq!(offer.player, player);
        apply(
            &mut game,
            Command::ChooseTableConversion {
                player,
                offer: offer.offer,
                accept: false,
            },
        );
    }
    normal_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "public record must replay the exact game state"
    );
    assert!(
        replay.record() == record,
        "public record replay must retain the semantic decisions"
    );
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        3
    );
}
