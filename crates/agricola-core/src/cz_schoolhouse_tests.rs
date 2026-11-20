use super::*;

fn school() -> CardId {
    CardId::try_from(107014).unwrap()
}
fn use_school() -> Command {
    serde_json::from_value(serde_json::json!({"type":"use_schoolhouse","player":0})).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("school-{}", game.ledger.len()), command)
        .unwrap();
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
    } else {
        game.recommend().expect("school continuation")
    };
    apply(game, command);
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..160 {
        if condition(game) {
            return;
        }
        progress(game);
    }
    panic!("school did not reach expected boundary");
}
fn fixture(other: &[CardId]) -> Game {
    fixture_at(other, "starting_player", 5)
}
fn unplaced_fixture(other: &[CardId], stock: Inventory) -> Game {
    let seed = (0..50)
        .find(|&seed| Game::new(seed, 0).unwrap().round_order[0] == "major_or_minor")
        .unwrap();
    let mut game = Game::new(seed, 0).unwrap();
    let mut hand = vec![
        school(),
        CardId::Woodcutter,
        CardId::ClayMixer,
        CardId::Lover,
    ];
    hand.extend_from_slice(other);
    game.state.card_table = CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
    for &card in std::iter::once(&school()).chain(other) {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Wood, 10), (Good::Clay, 10), (Good::Food, 10)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory = stock;
    game
}
fn fixture_at(other: &[CardId], space: &str, food: u32) -> Game {
    let mut game = unplaced_fixture(other, goods(&[(Good::Food, food)]));
    begin(&mut game, space);
    game
}
fn begin(game: &mut Game, space: &str) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        },
    );
    until(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
}

#[test]
fn cz_schoolhouse_printed_definition_executes() {
    let card = cards::card(school()).unwrap();
    assert_eq!(card.kind, cards::CardKind::MinorImprovement);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert!(card.additional_play_cost.is_empty());
    assert_eq!(card.printed_points, 1);
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1), (Good::Clay, 1)])
        }
    );
}

#[test]
fn cz_schoolhouse_minor_opportunity_becomes_one_ordinary_occupation() {
    let mut game = fixture(&[]);
    apply(&mut game, use_school());
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Woodcutter,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 4)]));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    let fact = game
        .state
        .trace
        .iter()
        .find_map(|e| {
            e.card
                .as_ref()
                .filter(|c| c.card == CardId::Woodcutter && e.stage == Stage::CardBody)
        })
        .unwrap();
    assert_eq!(fact.payment, goods(&[(Good::Food, 1)]));
    assert_eq!(cards::metadata(fact.card).kind, cards::CardKind::Occupation);
}

fn choose(game: &mut Game, card: CardId) {
    let command = Command::ChooseCard {
        player: 0,
        card,
        cost: CostChoice::Resources,
    };
    assert!(
        game.legal_actions().contains(&command),
        "{card:?}: {:?}",
        game.legal_actions()
    );
    apply(game, command);
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}
#[test]
fn cz_schoolhouse_rejects_minor_and_lost_source_atomically() {
    let mut game = fixture(&[]);
    apply(&mut game, use_school());
    let before = game.clone();
    assert!(
        game.apply(
            "wrong-kind",
            Command::ChooseCard {
                player: 0,
                card: CardId::Spices,
                cost: CostChoice::Resources
            }
        )
        .is_err()
    );
    assert!(
        game == before,
        "rejected choice leaves the complete game unchanged"
    );
    game.state
        .pending
        .as_mut()
        .unwrap()
        .school_replacement
        .as_mut()
        .unwrap()
        .opportunity = cards::ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 };
    let stale = game.clone();
    assert!(
        game.apply(
            "stale-opportunity",
            Command::ChooseCard {
                player: 0,
                card: CardId::Woodcutter,
                cost: CostChoice::Resources
            }
        )
        .is_err()
    );
    assert!(game == stale, "stale opportunity rejection is atomic");
    game.state
        .pending
        .as_mut()
        .unwrap()
        .school_replacement
        .as_mut()
        .unwrap()
        .opportunity = cards::ImprovementOpportunity::Minor;
    game.state.card_table = CardTable::new([
        vec![CardId::Woodcutter, CardId::ClayMixer],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let before = game.clone();
    assert!(
        game.apply(
            "lost-school",
            Command::ChooseCard {
                player: 0,
                card: CardId::Woodcutter,
                cost: CostChoice::Resources
            }
        )
        .is_err()
    );
    assert!(
        game == before,
        "rejected choice leaves the complete game unchanged"
    );
}
#[test]
fn cz_schoolhouse_keeps_printed_extra_food_costs() {
    let mut game = fixture_at(&[], "starting_player", 5);
    apply(&mut game, use_school());
    choose(&mut game, CardId::Lover);
    assert_eq!(
        game.state
            .pending
            .as_ref()
            .unwrap()
            .card_play
            .as_ref()
            .unwrap()
            .quote()
            .pay,
        goods(&[(Good::Food, 5)])
    );
    until(&mut game, |g| {
        g.state.trace.iter().any(|e| e.stage == Stage::CardBody)
    });
    assert!(game.state.players[0].inventory.is_empty());
    let body = game
        .state
        .trace
        .iter()
        .find(|e| e.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(body.payment, goods(&[(Good::Food, 5)]));
}

#[test]
fn cz_schoolhouse_traveling_salesman_keeps_both_ordered_opportunities() {
    let mut game = fixture_at(&[CardId::TravelingSalesman], "major_or_minor", 5);
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        },
    );
    for card in [CardId::Woodcutter, CardId::ClayMixer] {
        assert!(game.legal_actions().contains(&use_school()));
        apply(&mut game, use_school());
        choose(&mut game, card);
        until(&mut game, |g| {
            settled(g) || g.legal_actions().contains(&use_school())
        });
    }
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 3)]));
    let bodies: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|e| e.stage == Stage::CardBody)
        .map(|e| e.card.as_ref().unwrap())
        .collect();
    assert_eq!(bodies.len(), 2);
    assert!(
        bodies
            .iter()
            .all(|f| f.school_replacement.is_some() && f.payment == goods(&[(Good::Food, 1)]))
    );
}
#[test]
fn cz_schoolhouse_perpetual_student_receipt_and_fee_remain_real() {
    let mut game = fixture_at(&[CardId::PerpetualStudent], "starting_player", 0);
    assert!(game.legal_actions().contains(&use_school()));
    apply(&mut game, use_school());
    apply(
        &mut game,
        Command::ChooseRandomOccupation {
            player: 0,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "card-random-draw" && step.event.boundary.is_none()
        })
    });
    assert!(game.undo.is_some());
    apply(&mut game, Command::Advance);
    assert!(
        game.state.players[0].inventory.is_empty(),
        "draw queues the actual receipt"
    );
    assert!(game.undo.is_none());
    let drawn = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .random_occupation
        .as_ref()
        .unwrap()
        .drawn;
    assert!(game.state.card_table.hand(0).unwrap().contains(&drawn));
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 3)]));
    let receipts = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none()
        && matches!(&event.result, Some(rounds::LifecycleResult::ImmediateCardReceipt { card: CardId::PerpetualStudent, goods: received, from: GoodsSource::GeneralStock, .. }) if received == &goods(&[(Good::Food, 3)]))).count();
    assert_eq!(receipts, 1);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(
        game == restored,
        "save resumes the same actual occupation and payment"
    );
    let body = game
        .state
        .trace
        .iter()
        .find(|event| event.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(body.card, drawn);
    assert!(body.school_replacement.is_some());
    let expected_fee = 1 + cards::card(body.card)
        .unwrap()
        .additional_play_cost
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    assert_eq!(
        body.payment.get(&Good::Food).copied().unwrap_or(0) + body.begging,
        expected_fee
    );
    assert_eq!(
        game.state.players[0].begging,
        expected_fee.saturating_sub(3)
    );
    assert!(game.state.card_table.owned(0).unwrap().contains(&drawn));
    assert!(!game.state.card_table.hand(0).unwrap().contains(&drawn));
    let before = game.clone();
    assert!(
        game.apply(
            "school-student-undo-after-draw",
            Command::Undo { player: 0 }
        )
        .is_err()
    );
    assert!(
        game == before,
        "revealed random occupation cannot be undone"
    );
}

#[test]
fn cz_schoolhouse_businessman_and_merchant_additional_opportunities() {
    for source in [CardId::Businessman, CardId::Merchant] {
        let mut game = fixture(&[source]);
        apply(&mut game, use_school());
        choose(&mut game, CardId::Woodcutter);
        until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == source))
        });
        let timing = game.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|c| c.source_card == source)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        until(&mut game, |g| g.legal_actions().contains(&use_school()));
        apply(&mut game, use_school());
        choose(&mut game, CardId::ClayMixer);
        until(&mut game, settled);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Food, if source == CardId::Merchant { 2 } else { 3 })])
        );
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|e| e.stage == Stage::CardBody)
                .count(),
            2
        );
    }
}
#[test]
fn cz_schoolhouse_businessman_continues_once_into_both_salesman_leaves() {
    let mut game = fixture_at(
        &[CardId::TravelingSalesman, CardId::Businessman],
        "starting_player",
        10,
    );
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 1,
        },
    );
    apply(&mut game, use_school());
    choose(&mut game, CardId::Woodcutter);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Businessman)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Businessman)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    for card in [CardId::ClayMixer, CardId::Lover] {
        until(&mut game, |game| {
            game.legal_actions().contains(&use_school())
        });
        apply(&mut game, use_school());
        choose(&mut game, card);
    }
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 3)]));
    let bodies: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::CardBody)
        .map(|event| event.card.as_ref().unwrap())
        .collect();
    assert_eq!(
        bodies.iter().map(|fact| fact.card).collect::<Vec<_>>(),
        vec![CardId::Woodcutter, CardId::ClayMixer, CardId::Lover]
    );
    assert!(bodies.iter().all(|fact| fact.school_replacement.is_some()));
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source(&game, CardId::Businessman).event_id
        }),
        1
    );
}

#[test]
fn cz_schoolhouse_salesman_major_opportunity_does_not_earn_businessman_minor_tail() {
    let mut game = fixture(&[CardId::TravelingSalesman, CardId::Businessman]);
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        },
    );
    apply(&mut game, use_school());
    choose(&mut game, CardId::Woodcutter);
    until(&mut game, |game| {
        assert!(
            game.timing_observation().is_none_or(|timing| timing
                .choices
                .iter()
                .all(|choice| choice.source_card != CardId::Businessman)),
            "School preserves the replaced major opportunity without earning a minor tail"
        );
        settled(game)
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 4)]));
    let bodies: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::CardBody)
        .map(|event| event.card.as_ref().unwrap())
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0].card, CardId::Woodcutter);
    assert_eq!(
        bodies[0].school_replacement.unwrap().opportunity,
        cards::ImprovementOpportunity::Major { major_food_cost: 0 }
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source(&game, CardId::Businessman).event_id
        }),
        0
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source(&game, CardId::TravelingSalesman).event_id
        }),
        1
    );
}

#[test]
fn cz_schoolhouse_normal_deal_save_retry_undo_and_record() {
    let seed = (0..1000)
        .find(|&seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
            game.round_order[0] == "major_or_minor"
                && game.state.card_table.hand(0).unwrap().contains(&school())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_wood_4".into(),
        },
    );
    normal_until(&mut game, |g| {
        settled(g) && g.state.current_player == Some(0)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_clay_3".into(),
        },
    );
    normal_until(&mut game, |g| {
        settled(g) && g.state.round == 2 && g.state.current_player == Some(0)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c, Command::ChooseCard {card,..} if *card==school()))
    });
    choose(&mut game, school());
    normal_until(&mut game, |g| {
        settled(g) && g.state.current_player == Some(0)
    });
    let before = game.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "major_or_minor".into(),
        },
    );
    until(&mut game, |g| g.legal_actions().contains(&use_school()));
    let command = use_school();
    let transition = game.apply("normal-school-choice", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-school-choice", command).unwrap(),
        transition
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let command = game.legal_actions().into_iter().find(|c| matches!(c, Command::ChooseCard {card,cost:CostChoice::Resources,..} if cards::on_play(*card,2).unwrap().is_empty() && cards::card(*card).unwrap().additional_play_cost.is_empty())).unwrap();
    let transition = game
        .apply("normal-school-occupation", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("normal-school-occupation", command.clone())
            .unwrap(),
        transition
    );
    assert_eq!(
        saved.apply("normal-school-occupation", command).unwrap(),
        transition
    );
    until(&mut game, settled);
    until(&mut saved, settled);
    assert!(
        game == saved,
        "restored continuation matches the complete game"
    );
    let body = game
        .state
        .trace
        .iter()
        .rev()
        .find(|e| e.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(body.payment, goods(&[(Good::Food, 1)]));
    assert!(body.school_replacement.is_some());
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "public record replays the completed school action"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before.state,
        "Undo restores the placement checkpoint"
    );
    assert_eq!(game.record(), before.record());
}

fn normal_progress(game: &mut Game) {
    let command = game.legal_actions().into_iter().find(|c| matches!(c, Command::Place {space,..} if !["starting_player", "major_or_minor", "occupation", "p5_occupation_or_family_growth"].contains(&space.as_str())));
    if let Some(command) = command {
        apply(game, command);
    } else {
        progress(game);
    }
}
fn normal_until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..1000 {
        if condition(game) {
            return;
        }
        normal_progress(game);
    }
    panic!("normal Schoolhouse continuation stalled");
}

fn source(game: &Game, card: CardId) -> card_table::CardPlayHistory {
    game.state
        .card_table
        .successful_plays()
        .find(|play| play.card == card)
        .unwrap()
}

fn return_owned_to_hand(game: &mut Game, owner: usize, card: CardId) {
    let mut table = serde_json::to_value(&game.state.card_table).unwrap();
    let card = serde_json::to_value(card).unwrap();
    table["owned"][owner]
        .as_array_mut()
        .unwrap()
        .retain(|candidate| candidate != &card);
    table["hands"][owner]
        .as_array_mut()
        .unwrap()
        .push(card.clone());
    table["activations"]
        .as_array_mut()
        .unwrap()
        .retain(|activation| activation["card"] != card);
    game.state.card_table = serde_json::from_value(table).unwrap();
}

#[test]
fn cz_schoolhouse_retains_occupation_rewards_without_improvement_rewards() {
    let mut game = fixture(&[
        CardId::Patron,
        CardId::Engineer,
        CardId::JunkRoom,
        CardId::NlCornSheaf,
    ]);
    apply(&mut game, use_school());
    choose(&mut game, CardId::Woodcutter);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 6)]));
    let body = game
        .state
        .trace
        .iter()
        .find(|event| event.stage == Stage::CardBody)
        .unwrap();
    assert_eq!(body.card.as_ref().unwrap().card, CardId::Woodcutter);
    assert_eq!(
        body.card.as_ref().unwrap().payment,
        goods(&[(Good::Food, 1)])
    );
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| match &event.result {
            Some(rounds::LifecycleResult::ImmediateCardReceipt { card, .. })
                if event.boundary.is_none() =>
            {
                Some(*card)
            }
            Some(rounds::LifecycleResult::AbilityReceipt { source, .. })
                if event.boundary.is_none() =>
            {
                Some(source.card())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        receipts
            .iter()
            .filter(|&&card| card == CardId::Patron)
            .count(),
        1
    );
    assert!(
        receipts
            .iter()
            .all(|card| ![CardId::Engineer, CardId::JunkRoom, CardId::NlCornSheaf].contains(card))
    );
}

#[test]
fn cz_schoolhouse_rechecks_source_and_opportunity_before_payment_and_activation() {
    let mut selected = fixture(&[]);
    apply(&mut selected, use_school());
    for checkpoint in [Stage::ActionChoice, Stage::CardPaymentBody, Stage::CardBody] {
        let mut at_checkpoint = selected.clone();
        if checkpoint != Stage::ActionChoice {
            choose(&mut at_checkpoint, CardId::Woodcutter);
            until(&mut at_checkpoint, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == checkpoint)
            });
        }
        for invalid in 0..4 {
            let mut game = at_checkpoint.clone();
            let replacement = game
                .state
                .pending
                .as_mut()
                .unwrap()
                .school_replacement
                .as_mut()
                .unwrap();
            match invalid {
                0 => replacement.source.owner = 1,
                1 => replacement.source.event_id += 1,
                2 => replacement.source.card = CardId::Spices,
                _ => {
                    replacement.opportunity =
                        cards::ImprovementOpportunity::Major { major_food_cost: 1 }
                }
            }
            let command = if checkpoint == Stage::ActionChoice {
                Command::ChooseCard {
                    player: 0,
                    card: CardId::Woodcutter,
                    cost: CostChoice::Resources,
                }
            } else {
                Command::Advance
            };
            let before = game.clone();
            assert!(
                game.apply("stale-school-authority", command).is_err(),
                "invalid source {invalid} at {checkpoint:?}"
            );
            assert!(
                game == before,
                "invalid source {invalid} at {checkpoint:?} changes no game field"
            );
        }
    }
}

#[test]
fn cz_schoolhouse_merchant_grant_cannot_outlive_its_source() {
    let mut granted = fixture(&[CardId::Merchant]);
    apply(&mut granted, use_school());
    choose(&mut granted, CardId::Woodcutter);
    until(&mut granted, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Merchant)
        })
    });
    let key = granted
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Merchant)
        .unwrap()
        .key;
    apply(&mut granted, Command::ChooseEffect { player: 0, key });
    until(&mut granted, |game| {
        game.legal_actions().contains(&use_school())
    });
    apply(&mut granted, use_school());
    for checkpoint in [Stage::ActionChoice, Stage::CardPaymentBody, Stage::CardBody] {
        let mut game = granted.clone();
        if checkpoint != Stage::ActionChoice {
            choose(&mut game, CardId::ClayMixer);
            until(&mut game, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == checkpoint)
            });
        }
        return_owned_to_hand(&mut game, 0, CardId::Merchant);
        let before = game.clone();
        let command = if checkpoint == Stage::ActionChoice {
            Command::ChooseCard {
                player: 0,
                card: CardId::ClayMixer,
                cost: CostChoice::Resources,
            }
        } else {
            Command::Advance
        };
        assert!(
            game.apply("lost-merchant-grant", command).is_err(),
            "lost grant at {checkpoint:?}"
        );
        assert!(
            game == before,
            "lost grant at {checkpoint:?} is rejected atomically"
        );
    }
}

fn teacher_fixture(owner: usize) -> Game {
    let mut game = Game::new(1, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![school(), CardId::Chief, CardId::Lover];
    hands[owner].push(CardId::TeacherOfNations);
    game.state.card_table = CardTable::new(hands).unwrap();
    for (owner, card) in [(0, school()), (owner, CardId::TeacherOfNations)] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &goods(&[(Good::Wood, 1), (Good::Clay, 1)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    game.state.players[0].inventory = goods(&[(Good::Food, 10)]);
    begin(&mut game, "starting_player");
    game
}

#[test]
fn cz_schoolhouse_teacher_discount_is_optional_and_preserves_printed_extra_costs() {
    for owner in [0, 1] {
        for (card, printed_extra) in [(CardId::Chief, 2), (CardId::Lover, 4)] {
            for discounted in [false, true] {
                let mut game = teacher_fixture(owner);
                let teacher = source(&game, CardId::TeacherOfNations);
                apply(&mut game, use_school());
                for cost in [
                    CostChoice::Resources,
                    CostChoice::OccupationFeeDiscount {
                        source: game
                            .state
                            .card_table
                            .rule_source(teacher.owner, teacher.card)
                            .unwrap(),
                    },
                ] {
                    assert!(
                        game.legal_actions().contains(&Command::ChooseCard {
                            player: 0,
                            card,
                            cost
                        }),
                        "School keeps both Teacher fee choices"
                    );
                }
                let cost = if discounted {
                    CostChoice::OccupationFeeDiscount {
                        source: game
                            .state
                            .card_table
                            .rule_source(teacher.owner, teacher.card)
                            .unwrap(),
                    }
                } else {
                    CostChoice::Resources
                };
                apply(
                    &mut game,
                    Command::ChooseCard {
                        player: 0,
                        card,
                        cost,
                    },
                );
                let fee = printed_extra + u32::from(!discounted);
                assert_eq!(
                    game.state
                        .pending
                        .as_ref()
                        .unwrap()
                        .card_play
                        .as_ref()
                        .unwrap()
                        .quote()
                        .pay,
                    goods(&[(Good::Food, fee)])
                );
                until(&mut game, settled);
                assert_eq!(
                    game.state.players[0].inventory,
                    goods(&[(Good::Food, 10 - fee)])
                );
                if owner == 1 {
                    assert_eq!(
                        game.state.players[1].inventory,
                        if discounted {
                            goods(&[(Good::Food, 1)])
                        } else {
                            Inventory::new()
                        }
                    );
                }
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
                assert_eq!(
                    body.occupation_fee_discount,
                    discounted.then_some(
                        game.state
                            .card_table
                            .rule_source(teacher.owner, teacher.card)
                            .unwrap()
                    )
                );
                assert!(body.school_replacement.is_some());
                let teacher_receipts: Vec<_> = game
                    .state
                    .lifecycle_trace
                    .iter()
                    .filter(|event| {
                        event.boundary.is_none()
                            && matches!(
                                &event.result,
                                Some(rounds::LifecycleResult::AbilityReceipt { source, .. })
                                    if source.card() == CardId::TeacherOfNations
                            )
                    })
                    .collect();
                assert_eq!(
                    teacher_receipts.len(),
                    usize::from(discounted && owner != 0)
                );
                for receipt in teacher_receipts {
                    assert_eq!(receipt.actor, Some(owner));
                    let Some(rounds::LifecycleResult::AbilityReceipt {
                        source,
                        from,
                        goods: received,
                        ..
                    }) = &receipt.result
                    else {
                        unreachable!()
                    };
                    assert_eq!(
                        source.source,
                        game.state
                            .card_table
                            .rule_source(teacher.owner, teacher.card)
                            .unwrap()
                    );
                    assert_eq!(*from, GoodsSource::GeneralStock);
                    assert_eq!(*received, goods(&[(Good::Food, 1)]));
                }
            }
        }
    }
}

#[test]
fn cz_schoolhouse_optional_finish_keeps_the_completed_compound_main_branch() {
    let mut starting = fixture(&[]);
    apply(&mut starting, use_school());
    assert!(
        starting
            .legal_actions()
            .contains(&Command::FinishAction { player: 0 })
    );
    apply(&mut starting, Command::FinishAction { player: 0 });
    until(&mut starting, settled);
    assert_eq!(starting.state.starting_player, 0);
    assert_eq!(
        starting.state.players[0].inventory,
        goods(&[(Good::Food, 5)])
    );
    assert!(
        !starting
            .state
            .trace
            .iter()
            .any(|event| event.stage == Stage::CardBody)
    );

    let mut renovation = unplaced_fixture(
        &[],
        goods(&[(Good::Clay, 2), (Good::Reed, 1), (Good::Food, 5)]),
    );
    crate::set_current_round_space_for_test(&mut renovation, "renovate_then_improvement");
    begin(&mut renovation, "renovate_then_improvement");
    assert!(!renovation.legal_actions().contains(&use_school()));
    let before = renovation.clone();
    assert!(
        renovation
            .apply("school-before-renovation", use_school())
            .is_err()
    );
    assert!(
        renovation == before,
        "School cannot bypass the mandatory renovation"
    );
    let renovate = renovation
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: crate::farm::FarmPlan::Renovate { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut renovation, renovate);
    until(&mut renovation, |game| {
        game.legal_actions().contains(&use_school())
    });
    apply(&mut renovation, use_school());
    apply(&mut renovation, Command::FinishAction { player: 0 });
    until(&mut renovation, settled);
    assert_eq!(
        renovation.state.players[0].farm.material(),
        crate::farm::HouseMaterial::Clay
    );
    assert_eq!(
        renovation.state.players[0].inventory,
        goods(&[(Good::Food, 5)])
    );
    assert!(
        !renovation
            .state
            .trace
            .iter()
            .any(|event| event.stage == Stage::CardBody)
    );
}

#[test]
fn cz_schoolhouse_normal_foreign_teacher_save_undo_and_semantic_public_record() {
    let seed = (0..2000)
        .find(|&seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
            game.round_order[0] == "major_or_minor"
                && game.state.card_table.hand(0).unwrap().contains(&school())
                && game
                    .state
                    .card_table
                    .hand(1)
                    .unwrap()
                    .contains(&CardId::TeacherOfNations)
                && game.state.card_table.hand(0).unwrap().iter().any(|&card| {
                    cards::metadata(card).kind == cards::CardKind::Occupation
                        && cards::on_play(card, 2).unwrap().is_empty()
                        && cards::card(card).unwrap().additional_play_cost.is_empty()
                })
        })
        .expect("normal E+Cz deal with School and an opposing Teacher");
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_wood_4".into(),
        },
    );
    normal_until(&mut game, |game| {
        settled(game) && game.state.current_player == Some(1)
    });
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().contains(&Command::ChooseCard {
            player: 1,
            card: CardId::TeacherOfNations,
            cost: CostChoice::Resources,
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::TeacherOfNations,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, settled);
    let teacher = source(&game, CardId::TeacherOfNations);
    normal_until(&mut game, |game| {
        settled(game) && game.state.current_player == Some(0)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_clay_3".into(),
        },
    );
    normal_until(&mut game, |game| {
        settled(game) && game.state.round == 2 && game.state.current_player == Some(0)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().contains(&Command::ChooseCard {
            player: 0,
            card: school(),
            cost: CostChoice::Resources,
        })
    });
    choose(&mut game, school());
    normal_until(&mut game, |game| {
        settled(game) && game.state.current_player == Some(0)
    });
    let before = game.clone();
    let owner_food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "major_or_minor".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().contains(&use_school())
    });
    apply(&mut game, use_school());
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
                Command::ChooseCard { card, cost: CostChoice::OccupationFeeDiscount { source }, .. }
                    if *source == game.state.card_table.rule_source(teacher.owner, teacher.card).unwrap() && cards::on_play(*card, 2).unwrap().is_empty()
                        && cards::card(*card).unwrap().additional_play_cost.is_empty()
            )
        })
        .expect("School occupation has a source-qualified foreign Teacher discount");
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let mut before_foreign_teacher = None;
    for current in [&mut game, &mut saved] {
        let receipt = current
            .apply("school-foreign-teacher-choice", command.clone())
            .unwrap();
        let once = current.clone();
        assert_eq!(
            current
                .apply("school-foreign-teacher-choice", command.clone())
                .unwrap(),
            receipt
        );
        assert!(
            *current == once,
            "retry does not award Teacher income twice"
        );
        until(current, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing.player == teacher.owner
                    && timing.choices.iter().any(|choice| {
                        choice.source_card == teacher.card
                            && choice.source_activation_event_id == Some(teacher.event_id)
                            && choice.execution == abilities::Execution::Mandatory
                    })
            })
        });
        assert_eq!(
            current.undo.as_ref().map(|checkpoint| checkpoint.actor),
            Some(0)
        );
        assert_eq!(
            current.state.players[teacher.owner]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            owner_food
        );
        if before_foreign_teacher.is_none() {
            before_foreign_teacher = Some(current.clone());
        }
        let timing = current.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|choice| {
                choice.source_card == teacher.card
                    && choice.source_activation_event_id == Some(teacher.event_id)
                    && choice.execution == abilities::Execution::Mandatory
            })
            .unwrap()
            .key;
        apply(
            current,
            Command::ChooseEffect {
                player: teacher.owner,
                key,
            },
        );
        assert!(
            current.undo.is_none(),
            "the foreign Teacher decision closes Undo"
        );
        until(current, settled);
        current.validate().unwrap();
    }
    assert!(game == saved, "save retains both independent card sources");
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        Some(&(owner_food + 1))
    );
    let body = game
        .state
        .trace
        .iter()
        .rev()
        .find(|event| event.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap()
        .clone();
    assert_eq!(
        body.occupation_fee_discount,
        Some(
            game.state
                .card_table
                .rule_source(teacher.owner, teacher.card)
                .unwrap()
        )
    );
    assert!(body.payment.is_empty());
    assert_eq!(
        body.school_replacement.unwrap().source,
        source(&game, school())
    );
    let after_foreign_teacher = game.clone();
    assert!(matches!(
        game.apply("school-after-foreign-undo", Command::Undo { player: 0 }),
        Err(RuleError::UndoUnavailable)
    ));
    assert!(
        game == after_foreign_teacher,
        "rejected Undo preserves the complete game after the foreign decision"
    );
    let record = game.record();
    let request = record
        .commands
        .iter()
        .find_map(|entry| {
            let value = serde_json::to_value(&entry.command).unwrap();
            (value["cost"]["kind"] == "occupation_fee_discount").then_some(value)
        })
        .unwrap();
    assert_eq!(
        request["cost"]["source"],
        serde_json::json!({
            "kind": "physical",
            "source": { "card": teacher.card, "owner": teacher.owner, "round": teacher.round },
        })
    );
    assert!(request["cost"]["source"].get("event_id").is_none());
    let replay = record
        .replay()
        .expect("School record resolves the opposing Teacher from its physical play reference");
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "public School replay preserves the complete state and every reference"
    );
    assert!(
        replay.record() == record,
        "public School replay preserves the full record"
    );
    for viewer in 0..PLAYER_COUNT {
        assert!(
            replay.observe(viewer).unwrap() == game.observe(viewer).unwrap(),
            "viewer {viewer}: public School replay observation differs"
        );
    }
    for player in 0..PLAYER_COUNT {
        assert_eq!(
            replay.game().state.players[player].inventory,
            game.state.players[player].inventory
        );
    }
    let replay_body = replay
        .game()
        .state
        .trace
        .iter()
        .rev()
        .find(|event| event.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(replay_body.card, body.card);
    assert_eq!(
        replay_body.occupation_fee_discount,
        replay
            .game()
            .state
            .card_table
            .rule_source(teacher.owner, CardId::TeacherOfNations)
    );
    assert_eq!(
        replay_body.school_replacement.unwrap().source,
        source(replay.game(), school())
    );
    let mut undoable = before_foreign_teacher.expect("saved before the foreign Teacher decides");
    let mut restarted: Game =
        serde_json::from_value(serde_json::to_value(&undoable).unwrap()).unwrap();
    restarted.validate().unwrap();
    assert!(
        restarted == undoable,
        "save retains the pre-decision Undo checkpoint"
    );
    let undo = Command::Undo { player: 0 };
    let receipt = undoable
        .apply("school-final-real-undo", undo.clone())
        .unwrap();
    assert_eq!(
        restarted
            .apply("school-final-real-undo", undo.clone())
            .unwrap(),
        receipt
    );
    assert!(restarted == undoable, "save resumes the same real Undo");
    let undone = undoable.clone();
    assert_eq!(
        undoable.apply("school-final-real-undo", undo).unwrap(),
        receipt
    );
    assert!(
        undoable == undone,
        "an Undo retry does not repeat the restoration"
    );
    undoable.validate().unwrap();
    assert!(
        undoable.state == before.state,
        "Undo before the foreign decision restores the complete pre-action state"
    );
    assert!(undoable.record() == before.record());
}
