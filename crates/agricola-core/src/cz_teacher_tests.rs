use super::*;
use crate::occupation_sources::RuleSource;

#[test]
fn cz_teacher_printed_definition_has_only_ordinary_occupation_cost() {
    let id = CardId::try_from(107004).unwrap();
    let definition = cards::card(id).expect("Teacher of Nations executes");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert!(definition.additional_play_cost.is_empty());
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(4));
}

fn discount(source: RuleSource) -> cards::CostChoice {
    cards::CostChoice::OccupationFeeDiscount { source }
}
fn table() -> (CardTable, RuleSource) {
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::TeacherOfNations, CardId::Cook];
    hands[1] = vec![CardId::Chief];
    let mut table = CardTable::new(hands).unwrap();
    let plan = table
        .prepare_play(
            0,
            CardId::TeacherOfNations,
            &Inventory::new(),
            cards::CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    table.commit_play(plan, 100).unwrap();
    let source = table.rule_source(0, CardId::TeacherOfNations).unwrap();
    assert!(matches!(source, RuleSource::Physical { .. }));
    (table, source)
}
#[test]
fn cz_teacher_discount_keeps_chief_printed_food_and_rejects_zero_fee() {
    let (table, source) = table();
    let plan = table
        .prepare_play(
            1,
            CardId::Chief,
            &goods(&[(Good::Food, 2)]),
            discount(source),
            Some(1),
            1,
        )
        .unwrap();
    assert_eq!(plan.quote().pay, goods(&[(Good::Food, 2)]));
    assert!(
        table
            .plan_play(1, CardId::Chief, discount(source), Some(0), 1)
            .is_err()
    );
    let own = table
        .prepare_play(
            0,
            CardId::Cook,
            &Inventory::new(),
            discount(source),
            Some(1),
            1,
        )
        .unwrap();
    assert!(own.quote().pay.is_empty());
    let ordinary = table
        .plan_play(1, CardId::Chief, cards::CostChoice::Resources, Some(2), 1)
        .unwrap();
    let discounted = table
        .plan_play(1, CardId::Chief, discount(source), Some(2), 1)
        .unwrap();
    assert_eq!(ordinary.quote().pay, goods(&[(Good::Food, 4)]));
    assert_eq!(discounted.quote().pay, goods(&[(Good::Food, 3)]));
    let granted = table
        .prepare_play_with_conditions_and_cost(
            1,
            CardId::Chief,
            &goods(&[(Good::Food, 5)]),
            discount(source),
            card_table::CardPlayConditions {
                occupation_food_cost: Some(2),
                ..Default::default()
            },
            goods(&[(Good::Food, 2)]),
            1,
        )
        .unwrap();
    assert_eq!(granted.quote().pay, goods(&[(Good::Food, 5)]));
    assert_eq!(granted.contextual_play_cost(), &goods(&[(Good::Food, 2)]));
}
#[test]
fn cz_teacher_discount_source_is_rechecked_before_final_play() {
    let (mut table, source) = table();
    let plan = table
        .prepare_play(
            1,
            CardId::Chief,
            &goods(&[(Good::Food, 2)]),
            discount(source),
            Some(1),
            1,
        )
        .unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[1] = vec![CardId::Chief];
    table = CardTable::new(hands).unwrap();
    let before = table.clone();
    assert!(table.commit_play(plan, 101).is_err());
    assert!(
        table == before,
        "missing source does not alter the card table"
    );
}

fn activate(game: &mut Game, owner: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            owner,
            card,
            &Inventory::new(),
            cards::CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}
fn fixture(student: bool) -> Game {
    let mut game = Game::new(1, 1).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::TeacherOfNations];
    hands[1] = vec![CardId::Cook, CardId::Chief];
    if student {
        hands[1].push(CardId::PerpetualStudent);
    }
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, CardId::TeacherOfNations);
    if student {
        activate(&mut game, 1, CardId::PerpetualStudent);
    } else {
        activate(&mut game, 1, CardId::Cook);
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    game.state.players[1].inventory = goods(&[(Good::Food, 2)]);
    game
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("cz-teacher-{}", game.ledger.len()), command)
        .unwrap();
}
fn progress(game: &mut Game) {
    let action = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                },
            )
    } else {
        game.recommend().unwrap()
    };
    apply(game, action);
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..150 {
        if condition(game) {
            return;
        }
        progress(game);
    }
    panic!("expected occupation boundary");
}
fn finish(game: &mut Game) {
    until(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
fn begin(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 1,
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
}
fn teacher_source(game: &Game) -> RuleSource {
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::TeacherOfNations)
        .unwrap();
    assert!(matches!(source, RuleSource::Physical { .. }));
    source
}
#[test]
fn cz_teacher_foreign_actual_play_awards_supply_food_once_after_payment() {
    let mut game = fixture(false);
    begin(&mut game);
    let source = teacher_source(&game);
    let command = Command::ChooseCard {
        player: 1,
        card: CardId::Chief,
        cost: discount(source),
    };
    assert!(game.legal_actions().contains(&command));
    let receipt = game.apply("teacher-choice", command.clone()).unwrap();
    assert_eq!(game.apply("teacher-choice", command).unwrap(), receipt);
    assert!(game.state.players[0].inventory.is_empty());
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(
        game == restored,
        "save restoration preserves the complete game"
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert!(game.state.players[1].inventory.is_empty());
    let body = game
        .state
        .trace
        .iter()
        .find(|e| e.stage == Stage::CardBody)
        .unwrap();
    assert_eq!(
        body.card.as_ref().unwrap().occupation_fee_discount,
        Some(source)
    );
    assert_eq!(
        body.card.as_ref().unwrap().payment,
        goods(&[(Good::Food, 2)])
    );
    let receipts: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| {
        event.actor == Some(0) && event.boundary.is_none()
            && matches!(&event.result, Some(rounds::LifecycleResult::AbilityReceipt { source, from, goods, .. })
                if source.card() == CardId::TeacherOfNations && source.source.user() == 0
                    && *from == GoodsSource::GeneralStock && goods == &super::goods(&[(Good::Food, 1)]))
    }).collect();
    assert_eq!(receipts.len(), 1);
}
#[test]
fn cz_teacher_random_student_uses_the_same_source_qualified_fee_choice() {
    let mut game = fixture(true);
    let before_placement = game.state.clone();
    begin(&mut game);
    let source = teacher_source(&game);
    assert!(
        serde_json::from_value::<Command>(
            serde_json::json!({"type":"choose_random_occupation","player":1})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<RecordDecision>(serde_json::json!({
            "type": "choose_random_occupation", "player": 1
        }))
        .is_err()
    );
    let command: Command = serde_json::from_value(
        serde_json::json!({"type":"choose_random_occupation","player":1,"cost":discount(source)}),
    )
    .expect("Student has explicit ordinary fee choice");
    assert!(game.legal_actions().contains(&command));
    let receipt = game
        .apply("student-discount-choice", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("student-discount-choice", command).unwrap(),
        receipt
    );
    assert!(game == once, "retry does not start another random draw");
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "card-random-draw" && step.event.boundary.is_none()
        })
    });
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 1 });
    assert!(
        undone.state == before_placement,
        "Undo before reveal restores the placement checkpoint"
    );
    assert!(
        !undone
            .state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Chief)
    );
    assert!(undone.state.players[0].inventory.is_empty());
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    apply(&mut game, Command::Advance);
    apply(&mut restored, Command::Advance);
    let after_draw = game.clone();
    assert!(
        game.apply(
            "student-undo-after-discounted-draw",
            Command::Undo { player: 1 }
        )
        .is_err()
    );
    assert!(game == after_draw, "revealed occupation cannot be undone");
    finish(&mut game);
    finish(&mut restored);
    assert!(
        game == restored,
        "Student save resumes with the same discounted draw"
    );
    let request = game
        .record()
        .commands
        .into_iter()
        .find_map(|entry| {
            let value = serde_json::to_value(entry.command).unwrap();
            (value["type"] == "choose_random_occupation").then_some(value)
        })
        .unwrap();
    assert_eq!(
        request,
        serde_json::json!({
            "type": "choose_random_occupation", "player": 1,
            "cost": {"kind": "occupation_fee_discount", "source": {
                "kind":"physical", "source":{"card": source.card(), "owner": source.user(), "round": 1}
            }}
        })
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    let body = game
        .state
        .trace
        .iter()
        .find(|e| e.stage == Stage::CardBody)
        .unwrap();
    assert_eq!(
        body.card.as_ref().unwrap().occupation_fee_discount,
        Some(source)
    );
    assert_eq!(game.state.card_table.occupation_count(1).unwrap(), 2);
    let (payment, food_remaining) = match body.card.as_ref().unwrap().card {
        CardId::Cook => (Inventory::new(), 5),
        CardId::Chief => (goods(&[(Good::Food, 2)]), 3),
        _ => panic!("Student must draw one of the two physical hand occupations"),
    };
    assert_eq!(body.card.as_ref().unwrap().payment, payment);
    assert_eq!(
        game.state.players[1].inventory,
        goods(&[(Good::Food, food_remaining)])
    );
}

#[test]
fn cz_teacher_missing_source_at_payment_body_rejects_without_stock_change() {
    let mut game = fixture(false);
    begin(&mut game);
    let source = teacher_source(&game);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Chief,
            cost: discount(source),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::CardPaymentBody)
            && g.state.lifecycle.is_empty()
    });
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[1] = vec![CardId::Chief];
    game.state.card_table = CardTable::new(hands).unwrap();
    let before = game.clone();
    assert!(
        game.apply("lost-teacher-payment", Command::Advance)
            .is_err()
    );
    assert!(
        game == before,
        "rejected operation leaves the game unchanged"
    );
}
#[test]
fn cz_teacher_owner_uses_discount_without_owner_income() {
    let mut game = Game::new(1, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::TeacherOfNations, CardId::Cook];
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, CardId::TeacherOfNations);
    game.state.players[0].inventory.clear();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let source = teacher_source(&game);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Cook,
            cost: discount(source),
        },
    );
    finish(&mut game);
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn cz_teacher_normal_e_cz_deal_save_retry_undo_and_public_record() {
    let mut game = Game::with_decks(5, 0, vec![cards::Deck::E, cards::Deck::Cz]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::TeacherOfNations)
    );
    until(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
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
        Command::ChooseCard {
            player: 0,
            card: CardId::TeacherOfNations,
            cost: cards::CostChoice::Resources,
        },
    );
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    let before = game.state.clone();
    let command = Command::Place {
        player: 1,
        worker: 0,
        space: "p5_occupation_or_family_growth".into(),
    };
    let receipt = game.apply("normal-teacher-place", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-teacher-place", command).unwrap(),
        receipt
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let source = teacher_source(&game);
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    cost: cards::CostChoice::OccupationFeeDiscount { .. },
                    ..
                }
            )
        })
        .expect("real opposing hand has a discounted occupation");
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(&mut game, command);
    let mut undo_probe = game.clone();
    apply(&mut undo_probe, Command::Undo { player: 1 });
    assert!(
        (undo_probe.state) == (before),
        "complete test state changed"
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(
        game == restored,
        "save restoration preserves the complete game"
    );
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(food_before + 1))
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .find(|e| e.actor == 1 && e.stage == Stage::CardBody)
            .unwrap()
            .card
            .as_ref()
            .unwrap()
            .occupation_fee_discount,
        Some(source)
    );
    game.validate().unwrap();
    assert!(
        (game.record().replay().unwrap().game().state) == (game.state),
        "complete test state changed"
    );
    let settled = game.clone();
    assert_eq!(
        game.apply(
            "teacher-undo-after-foreign-choice",
            Command::Undo { player: 1 }
        ),
        Err(RuleError::UndoUnavailable)
    );
    assert!((game) == (settled), "complete test state changed");
}

#[test]
fn cz_teacher_therapist_preserves_discount_once_and_chief_extra_begging() {
    let mut game = Game::new(1, 1).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::TeacherOfNations, CardId::Therapist];
    hands[1] = vec![CardId::Cook, CardId::Woodcutter, CardId::Chief];
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, CardId::TeacherOfNations);
    activate(&mut game, 0, CardId::Therapist);
    activate(&mut game, 1, CardId::Cook);
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    game.state.players[1].inventory.clear();
    begin(&mut game);
    let source = teacher_source(&game);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Woodcutter,
            cost: discount(source),
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| matches!(c.effect, rule_actions::TimingEffect::ReplaceOccupation))
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| matches!(c.effect, rule_actions::TimingEffect::ReplaceOccupation))
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: timing.player,
            key,
        },
    );
    until(&mut game, |g| g.occupation_replacement_waiting().is_some());
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Chief,
            cost: discount(source),
        },
    );
    finish(&mut game);
    assert!(
        !game
            .state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert_eq!(game.state.players[1].begging, 1);
    let bodies: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|e| e.stage == Stage::CardBody)
        .collect();
    assert_eq!(bodies.len(), 1);
    let fact = bodies[0].card.as_ref().unwrap();
    assert_eq!(fact.card, CardId::Chief);
    assert_eq!(fact.payment, goods(&[(Good::Food, 1)]));
    assert_eq!(fact.begging, 1);
    assert_eq!(fact.occupation_fee_discount, Some(source));
}

#[test]
fn cz_teacher_fabricated_source_fields_reject_atomically_at_choice() {
    let mut game = fixture(false);
    begin(&mut game);
    let source = teacher_source(&game);
    let physical = source.physical();
    let invalid = [
        crate::occupation_sources::PhysicalRuleSource {
            owner: 1,
            ..physical
        },
        crate::occupation_sources::PhysicalRuleSource {
            card: CardId::Cook,
            ..physical
        },
        crate::occupation_sources::PhysicalRuleSource {
            activation_event_id: physical.activation_event_id + 1,
            ..physical
        },
        crate::occupation_sources::PhysicalRuleSource {
            activation_event_id: 0,
            ..physical
        },
        crate::occupation_sources::PhysicalRuleSource {
            owner: 4,
            activation_event_id: u64::MAX,
            ..physical
        },
    ]
    .map(|source| RuleSource::Physical { source });
    for (index, source) in invalid.into_iter().enumerate() {
        let before = game.clone();
        let command = Command::ChooseCard {
            player: 1,
            card: CardId::Chief,
            cost: discount(source),
        };
        assert!(!game.legal_actions().contains(&command));
        assert!(
            game.apply(&format!("fabricated-teacher-{index}"), command)
                .is_err()
        );
        assert!(
            game == before,
            "invalid Teacher source must leave every game field unchanged"
        );
    }
}

#[test]
fn cz_teacher_optional_full_fee_and_zero_fee_produce_no_income() {
    let mut ordinary = fixture(false);
    ordinary.state.players[1].inventory = goods(&[(Good::Food, 3)]);
    begin(&mut ordinary);
    let source = teacher_source(&ordinary);
    assert!(ordinary.legal_actions().contains(&Command::ChooseCard {
        player: 1,
        card: CardId::Chief,
        cost: discount(source),
    }));
    let full_fee = Command::ChooseCard {
        player: 1,
        card: CardId::Chief,
        cost: cards::CostChoice::Resources,
    };
    assert!(ordinary.legal_actions().contains(&full_fee));
    apply(&mut ordinary, full_fee);
    finish(&mut ordinary);
    assert!(ordinary.state.players[0].inventory.is_empty());
    assert!(ordinary.state.players[1].inventory.is_empty());
    let fact = ordinary
        .state
        .trace
        .iter()
        .find(|e| e.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(fact.payment, goods(&[(Good::Food, 3)]));
    assert_eq!(fact.occupation_fee_discount, None);

    let mut zero_fee = Game::new(1, 1).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::TeacherOfNations];
    hands[1] = vec![CardId::Chief];
    zero_fee.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut zero_fee, 0, CardId::TeacherOfNations);
    zero_fee.state.players[0].inventory.clear();
    zero_fee.state.players[1].inventory = goods(&[(Good::Food, 2)]);
    begin(&mut zero_fee);
    assert!(!zero_fee.legal_actions().iter().any(|c| matches!(
        c,
        Command::ChooseCard {
            cost: cards::CostChoice::OccupationFeeDiscount { .. },
            ..
        }
    )));
    apply(
        &mut zero_fee,
        Command::ChooseCard {
            player: 1,
            card: CardId::Chief,
            cost: cards::CostChoice::Resources,
        },
    );
    finish(&mut zero_fee);
    assert!(zero_fee.state.players[0].inventory.is_empty());
    let fact = zero_fee
        .state
        .trace
        .iter()
        .find(|e| e.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(fact.payment, goods(&[(Good::Food, 2)]));
    assert_eq!(fact.occupation_fee_discount, None);
}

#[test]
fn cz_teacher_therapist_blocked_full_pool_retains_original_fee_choice_once() {
    let mut game = Game::new(1, 1).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::TeacherOfNations, CardId::Therapist];
    hands[1] = vec![
        CardId::PerpetualStudent,
        CardId::Cook,
        CardId::DanceInstructor,
        CardId::Ratcatcher,
    ];
    game.state.card_table = CardTable::new(hands).unwrap();
    for (owner, card) in [
        (0, CardId::TeacherOfNations),
        (0, CardId::Therapist),
        (1, CardId::PerpetualStudent),
        (1, CardId::Cook),
    ] {
        activate(&mut game, owner, card);
    }
    game.state.round = 10;
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    game.state.players[1].inventory.clear();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let source = teacher_source(&game);
    let original = Command::ChooseCard {
        player: 1,
        card: CardId::DanceInstructor,
        cost: discount(source),
    };
    apply(&mut game, original.clone());
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| matches!(c.effect, rule_actions::TimingEffect::ReplaceOccupation))
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| matches!(c.effect, rule_actions::TimingEffect::ReplaceOccupation))
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: timing.player,
            key,
        },
    );
    until(&mut game, |g| g.occupation_replacement_waiting().is_some());
    assert_eq!(game.legal_actions(), vec![original.clone()]);
    apply(&mut game, original);
    finish(&mut game);
    let bodies: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|e| e.stage == Stage::CardBody)
        .collect();
    assert_eq!(bodies.len(), 1);
    let fact = bodies[0].card.as_ref().unwrap();
    assert_eq!(fact.card, CardId::DanceInstructor);
    assert_eq!(fact.payment, goods(&[(Good::Food, 1)]));
    assert_eq!(fact.occupation_fee_discount, Some(source));
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 4)]));
    assert_eq!(game.state.players[1].begging, 0);
    assert_eq!(game.state.card_table.occupation_count(1).unwrap(), 2);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::DanceInstructor)
    );
    assert!(
        !game
            .state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::DanceInstructor)
    );
    assert_eq!(
        game.state
            .card_table
            .successful_plays()
            .filter(|play| play.owner == 1 && play.card == CardId::DanceInstructor)
            .count(),
        1
    );
}

#[test]
fn cz_teacher_public_record_replays_and_resolves_teacher_reactivated_after_undo() {
    let mut game = Game::with_decks(5, 0, vec![cards::Deck::E, cards::Deck::Cz]).unwrap();
    until(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    let before_teacher = game.clone();
    let play_teacher = |game: &mut Game| {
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
                card: CardId::TeacherOfNations,
                cost: cards::CostChoice::Resources,
            },
        );
        finish(game);
        game.validate().unwrap();
    };
    play_teacher(&mut game);
    let source = teacher_source(&game);
    let mut reactivated: Game =
        serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    reactivated.validate().unwrap();
    assert!(
        reactivated == game,
        "save preserves the Teacher activation and its Undo checkpoint"
    );
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    cost: cards::CostChoice::OccupationFeeDiscount { .. },
                    ..
                }
            )
        })
        .expect("ordinary opposing occupation can use the current Teacher activation");
    apply(&mut game, command);
    finish(&mut game);
    game.validate().unwrap();
    let body = game
        .state
        .trace
        .iter()
        .rev()
        .find(|event| event.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(body.occupation_fee_discount, Some(source));
    let record = game.record();
    let request = record
        .commands
        .iter()
        .find_map(|entry| {
            let value = serde_json::to_value(&entry.command).unwrap();
            (value["cost"]["kind"] == "occupation_fee_discount").then_some(value)
        })
        .expect("public record retains the chosen Teacher discount");
    let recorded_discount: RecordDecision = serde_json::from_value(request.clone()).unwrap();
    assert_eq!(
        request["cost"]["source"],
        serde_json::json!({
            "kind":"physical", "source":{"card": source.card(), "owner": source.user(), "round": 1}
        })
    );
    assert!(
        request["cost"]["source"]["source"]
            .get("activation_event_id")
            .is_none()
    );
    let mut runtime_id_in_record = request;
    runtime_id_in_record["cost"]["source"]["source"]["activation_event_id"] =
        source.activation_event_id().into();
    assert!(serde_json::from_value::<RecordDecision>(runtime_id_in_record).is_err());
    let replay = record
        .replay()
        .expect("ordinary Teacher decisions replay with their exact runtime references");
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "public replay preserves the complete state and every reference"
    );
    assert!(
        replay.record() == record,
        "public replay preserves the full record"
    );
    assert!(
        game.undo.is_none(),
        "the foreign Teacher decision closes Undo"
    );
    for viewer in 0..PLAYER_COUNT {
        assert!(
            replay.observe(viewer).unwrap() == game.observe(viewer).unwrap(),
            "viewer {viewer}: public Teacher replay observation differs"
        );
    }

    let undo = Command::Undo { player: 0 };
    let receipt = reactivated
        .apply("teacher-final-real-undo", undo.clone())
        .unwrap();
    let undone = reactivated.clone();
    assert_eq!(
        reactivated
            .apply("teacher-final-real-undo", undo.clone())
            .unwrap(),
        receipt
    );
    assert!(
        reactivated == undone,
        "an Undo retry does not alter the restored game"
    );
    let mut restarted: Game =
        serde_json::from_value(serde_json::to_value(&reactivated).unwrap()).unwrap();
    assert_eq!(
        restarted.apply("teacher-final-real-undo", undo).unwrap(),
        receipt
    );
    assert!(
        restarted == undone,
        "save preserves the accepted Undo receipt"
    );
    reactivated.validate().unwrap();
    assert!(
        reactivated.state == before_teacher.state,
        "actual Undo restores the complete state before Teacher was played"
    );
    assert!(reactivated.record() == before_teacher.record());

    play_teacher(&mut reactivated);
    let new_source = teacher_source(&reactivated);
    assert_ne!(
        new_source.activation_event_id(),
        source.activation_event_id()
    );
    apply(
        &mut reactivated,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    until(&mut reactivated, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let resolved = recorded_discount.resolve(&reactivated).unwrap();
    assert!(matches!(
        &resolved,
        Command::ChooseCard {
            player: 1,
            card,
            cost: cards::CostChoice::OccupationFeeDiscount { source },
        } if *card == body.card && *source == new_source
    ));
    apply(&mut reactivated, resolved);
    finish(&mut reactivated);
    reactivated.validate().unwrap();
    let reactivated_body = reactivated
        .state
        .trace
        .iter()
        .rev()
        .find(|event| event.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(reactivated_body.card, body.card);
    assert_eq!(reactivated_body.occupation_fee_discount, Some(new_source));
    assert_eq!(reactivated_body.payment, body.payment);
    for player in 0..PLAYER_COUNT {
        assert_eq!(
            reactivated.state.players[player].inventory,
            game.state.players[player].inventory
        );
    }
}

#[test]
fn cz_jack_teacher_one_discount_pays_both_other_users_in_physical_first_order() {
    use crate::occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease};
    let mut game = Game::new(1, 2).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::TeacherOfNations],
        vec![CardId::JackOfAllTrades],
        vec![CardId::Cook, CardId::Chief],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [
        (0, CardId::TeacherOfNations),
        (1, CardId::JackOfAllTrades),
        (2, CardId::Cook),
    ] {
        activate(&mut game, owner, card);
    }
    let event_id = game.allocate_id().unwrap();
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(1, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game
                .state
                .card_table
                .physical_rule_source(0, CardId::TeacherOfNations)
                .unwrap(),
            event_id,
        },
        expiry: LeaseExpiry::WorkTurnEnd { event_id: 700 },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    for actor in &mut game.state.players {
        actor.inventory.clear();
    }
    game.state.players[2].inventory = goods(&[(Good::Food, 2)]);
    let cost = discount(lease.rule_source());
    assert!(game.occupation_cost_choices(1).contains(&cost));
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 2,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::Chief,
                    ..
                }
            )
        })
    });
    let command = Command::ChooseCard {
        player: 2,
        card: CardId::Chief,
        cost: cost.clone(),
    };
    assert!(game.legal_actions().contains(&command));
    let receipt = game
        .apply("borrowed-teacher-choice", command.clone())
        .unwrap();
    let chosen = game.clone();
    assert_eq!(
        game.apply("borrowed-teacher-choice", command).unwrap(),
        receipt
    );
    assert!((game) == (chosen), "complete test state changed");
    let mut undo_probe = game.clone();
    apply(&mut undo_probe, Command::Undo { player: 2 });
    assert!(
        (undo_probe.state) == (before),
        "complete test state changed"
    );
    assert!(game.state.players[0].inventory.is_empty());
    assert!(
        game.state.players[1].inventory.is_empty(),
        "no reward precedes successful CardPlay.After"
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!((game) == (restored), "complete test state changed");
    assert_eq!(game.state.players[2].inventory.get(&Good::Food), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.card_table.occupation_count(1).unwrap(), 1);
    let rewards: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| {
            if event.boundary.is_some() {
                return None;
            }
            match &event.result {
                Some(rounds::LifecycleResult::AbilityReceipt {
                    source,
                    from,
                    goods,
                    ..
                }) if source.card() == CardId::TeacherOfNations => {
                    assert_eq!(*from, GoodsSource::GeneralStock);
                    assert_eq!(goods, &super::goods(&[(Good::Food, 1)]));
                    assert_eq!(event.actor, Some(source.source.user()));
                    Some(source.source)
                }
                _ => None,
            }
        })
        .collect();
    assert_eq!(
        rewards,
        vec![teacher_source(&game), lease.rule_source()],
        "actual reward Bodies resolve the physical user0 before borrowed user1"
    );
    let body = game
        .state
        .trace
        .iter()
        .find(|event| event.actor == 2 && event.stage == Stage::CardBody)
        .unwrap();
    let fact = body.card.as_ref().unwrap();
    assert_eq!(fact.occupation_fee_discount, Some(lease.rule_source()));
    assert_eq!(
        fact.payment,
        goods(&[(Good::Food, 2)]),
        "one fee discount does not remove Chief's extra Food2"
    );
    let record = game.record();
    let recorded_cost = record::RecordCostChoice::OccupationFeeDiscount {
        source: record::OccupationFeeReference::Borrowed {
            jack: record::PhysicalCardReference {
                card: CardId::JackOfAllTrades,
                owner: 1,
                round: 1,
            },
            copied: record::PhysicalCardReference {
                card: CardId::TeacherOfNations,
                owner: 0,
                round: 1,
            },
        },
    };
    assert!(record.commands.iter().any(|entry| matches!(&entry.command,
        record::RecordDecision::ChooseCard { player: 2, card: CardId::Chief, cost: recorded } if recorded == &recorded_cost)));
    let wire = serde_json::to_string(&record).unwrap();
    assert!(!wire.contains("activation_event_id") && !wire.contains("lease_event_id"));
    assert_eq!(
        serde_json::from_value::<record::GameRecord>(serde_json::to_value(&record).unwrap())
            .unwrap(),
        record
    );
    let settled = game.clone();
    assert_eq!(
        game.apply(
            "borrowed-teacher-undo-after-foreign-choice",
            Command::Undo { player: 2 }
        ),
        Err(RuleError::UndoUnavailable)
    );
    assert!((game) == (settled), "complete test state changed");
}

#[test]
fn therapist_replacement_clay_starter_uses_transferred_food_for_mandatory_renovation() {
    let mut game = Game::new(1, 1).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::Therapist];
    hands[1] = vec![CardId::Cook, CardId::Woodcutter, CardId::ClayStarter];
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, CardId::Therapist);
    activate(&mut game, 1, CardId::Cook);
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
    begin(&mut game);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Woodcutter,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing.choices.iter().any(|choice| {
                matches!(choice.effect, rule_actions::TimingEffect::ReplaceOccupation)
            })
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| matches!(choice.effect, rule_actions::TimingEffect::ReplaceOccupation))
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: timing.player,
            key,
        },
    );
    until(&mut game, |g| g.occupation_replacement_waiting().is_some());
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::ClayStarter,
            cost: cards::CostChoice::Resources,
        },
    );
    finish(&mut game);
    assert_eq!(
        game.state.players[1].farm.material(),
        farm::HouseMaterial::Clay
    );
    assert!(game.state.players[1].inventory.is_empty());
    assert_eq!(game.state.players[1].begging, 0);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::ClayStarter)
    );
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
}
