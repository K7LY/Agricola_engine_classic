use super::*;
const SPACE: &str = action_spaces::PRIVATE_SCHOOL_SPACE;
#[test]
fn g_private_school_has_printed_alternative_cost_no_prerequisite_and_one_point() {
    let school = CardId::try_from(108096).unwrap();
    let d = cards::card(school).expect("Private School executes");
    assert_eq!(
        d.cost,
        cards::CardCost::ResourceAlternatives {
            options: vec![goods(&[(Good::Wood, 3)]), goods(&[(Good::Clay, 3)])]
        }
    );
    assert_eq!(d.prerequisite, cards::Prerequisite::None);
    assert_eq!(d.printed_points, 1);
}

fn fixture(visitor_hand: Vec<CardId>) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::PrivateSchool, CardId::Academic],
        visitor_hand,
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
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
    game
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-school-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..240 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["forest", "clay_pit", "reed_bank", "fishing", "traveling_players", "day_laborer", "grain_seeds", "p5_reed_stone_wood", "p5_wood_4", "p5_clay_3"].contains(&space.as_str()))).cloned())
            .or_else(|| game.recommend()).expect("occupation space continues");
        apply(game, command);
    }
    panic!("occupation space boundary did not appear");
}
fn ready(game: &Game, player: usize) -> bool {
    game.state.current_player == Some(player)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}

#[test]
fn g_private_school_owner_needs_no_food_and_visitor_pays_fee_plus_real_occupation_cost() {
    let mut owner = fixture(vec![]);
    owner.state.players[0].inventory.clear();
    assert_eq!(owner.action_space_fee(0, SPACE).unwrap(), None);
    let place = Command::Place {
        player: 0,
        worker: 0,
        space: SPACE.into(),
    };
    assert!(owner.legal_actions().contains(&place));
    apply(&mut owner, place);
    drive(&mut owner, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Academic,
                    ..
                }
            )
        })
    });
    let command = owner
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Academic,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut owner, command);
    drive(&mut owner, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(owner.state.players[0].inventory.is_empty());
    assert!(
        owner
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Academic)
    );

    let mut visitor = fixture(vec![CardId::Chief]);
    visitor.state.current_player = Some(1);
    visitor.state.players[0].inventory.clear();
    visitor.state.players[1].inventory = goods(&[(Good::Food, 2)]);
    let place = Command::Place {
        player: 1,
        worker: 0,
        space: SPACE.into(),
    };
    assert!(!visitor.legal_actions().contains(&place));
    assert!(
        visitor
            .apply("short-occupation-fee", place.clone())
            .is_err()
    );
    visitor.state.players[1].inventory = goods(&[(Good::Food, 3)]);
    assert!(visitor.legal_actions().contains(&place));
    apply(&mut visitor, place);
    drive(&mut visitor, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Chief,
                    ..
                }
            )
        })
    });
    assert_eq!(
        visitor.state.players[0].inventory.get(&Good::Food),
        Some(&1)
    );
    assert_eq!(
        visitor.state.players[1].inventory.get(&Good::Food),
        Some(&2)
    );
    let command = visitor
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Chief,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut visitor, command);
    drive(&mut visitor, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(!visitor.state.players[1].inventory.contains_key(&Good::Food));
    assert_eq!(
        visitor.state.players[0].inventory.get(&Good::Food),
        Some(&1)
    );
    assert!(
        visitor
            .state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Chief)
    );
}

#[test]
fn private_school_allows_perpetual_student_to_play_a_random_occupation() {
    let mut game = fixture(vec![CardId::PerpetualStudent, CardId::Chief]);
    let prepared = game
        .state
        .card_table
        .plan_play(
            1,
            CardId::PerpetualStudent,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    game.state.current_player = Some(1);
    game.state.players[0].inventory.clear();
    game.state.players[1].inventory = goods(&[(Good::Food, 1)]);

    let visit = Command::Place {
        player: 1,
        worker: 0,
        space: SPACE.into(),
    };
    assert!(game.legal_actions().contains(&visit));
    apply(&mut game, visit);
    let choice = Command::ChooseRandomOccupation {
        player: 1,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |game| game.legal_actions().contains(&choice));
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert!(game.state.players[1].inventory.is_empty());
    apply(&mut game, choice);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Chief)
    );
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 1)]));
}

#[test]
fn g_private_school_normal_hand_paid_play_then_visit_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..2000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::PrivateSchool)
                && hands[1].iter().any(|&card| {
                    cards::metadata(card).kind == cards::CardKind::Occupation
                        && cards::card(card)
                            .is_ok_and(|definition| definition.additional_play_cost.is_empty())
                })
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    drive(&mut game, |game| ready(game, 0));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::PrivateSchool,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::PrivateSchool,
            cost: CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Wood, 3)]),
            },
        },
    );
    drive(&mut game, |game| game.state.round == 2 && ready(game, 0));
    let source = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == SPACE)
        .unwrap()
        .source;
    assert!(
        matches!(source, action_spaces::ActionSpaceSource::Card { source } if source.card == CardId::PrivateSchool && source.owner == 0)
    );
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::Place { space, .. } if space != SPACE))
        .unwrap();
    apply(&mut game, command);
    drive(&mut game, |game| ready(game, 1));
    let before = game.state.clone();
    let owner_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let visitor_food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    assert!(visitor_food >= 1);
    let command = game
        .legal_actions()
        .into_iter()
        .find(
            |command| matches!(command, Command::Place { player: 1, space, .. } if space == SPACE),
        )
        .unwrap();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let receipt = game
        .apply("normal-private-school-visit", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("normal-private-school-visit", command.clone())
            .unwrap(),
        receipt
    );
    assert_eq!(
        saved.apply("normal-private-school-visit", command).unwrap(),
        receipt
    );
    drive(&mut game, |game| {
        game.legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ChooseCard { player: 1, .. }))
    });
    drive(&mut saved, |game| {
        game.legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ChooseCard { player: 1, .. }))
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        owner_food + 1
    );
    assert_eq!(
        game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        visitor_food - 1
    );
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseCard { card, .. } if cards::card(*card).unwrap().additional_play_cost.is_empty())).unwrap();
    apply(&mut game, command.clone());
    apply(&mut saved, command);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    drive(&mut saved, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.subject, Some(LifecycleSubject::ActionSpaceFee { fee }) if fee.source.card == CardId::PrivateSchool && fee.goods == goods(&[(Good::Food, 1)]))));
    apply(&mut game, Command::Undo { player: 1 });
    assert_eq!(game.state, before);
}
