use super::*;
use crate::farm::{CellId, FarmPlan};

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("o-space-{}", game.ledger.len()), command)
        .unwrap();
}
fn finish(game: &mut Game) {
    for _ in 0..300 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        apply(game, game.recommend().expect("resolution has a next step"));
    }
    panic!("card-space action did not finish");
}
fn spielefest_fixture() -> Game {
    let card = CardId::try_from(105014).unwrap();
    let mut game = Game::new(84, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Woodcutter,
            CardId::WellBuilder,
            CardId::ClayPlasterer,
            card,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Food, 3)]);
    for id in [
        CardId::Woodcutter,
        CardId::WellBuilder,
        CardId::ClayPlasterer,
        card,
    ] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                id,
                &game.state.players[0].inventory,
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
        game.create_card_action_space(0, id, activation).unwrap();
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    game
}

#[test]
fn o_spielefest_other_player_pays_owner_before_permanent_points_and_retries_once() {
    let mut game = spielefest_fixture();
    game.state.current_player = Some(1);
    game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
    let before = game.state.clone();
    let place = Command::Place {
        player: 1,
        worker: 0,
        space: "spielefest".into(),
    };
    let receipt = game.apply("o-spielefest-visit", place.clone()).unwrap();
    assert_eq!(game.apply("o-spielefest-visit", place).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(game == restored, "restored Spielefest continuation differs");
    assert!(game.state.players[1].inventory.is_empty());
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert_eq!(
        action_spaces::earned_card_action_space_points(&game.state.trace, 1),
        2
    );
    assert_eq!(
        action_spaces::earned_card_action_space_points(&game.state.trace, 0),
        0
    );
    apply(&mut game, Command::Undo { player: 1 });
    assert!(
        game.state == before,
        "Undo did not restore Spielefest state"
    );
    assert_eq!(
        action_spaces::earned_card_action_space_points(&game.state.trace, 1),
        0
    );
}

#[test]
fn o_spielefest_owner_visits_without_food_and_failed_guest_payment_has_no_effect() {
    let mut game = spielefest_fixture();
    game.state.current_player = Some(1);
    let before = game.clone();
    assert!(
        game.apply(
            "o-spielefest-unpaid",
            Command::Place {
                player: 1,
                worker: 0,
                space: "spielefest".into(),
            }
        )
        .is_err()
    );
    assert!(game == before, "failed Spielefest payment mutated the game");
    game.state.current_player = Some(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "spielefest".into(),
        },
    );
    finish(&mut game);
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(
        action_spaces::earned_card_action_space_points(&game.state.trace, 0),
        2
    );
    assert!(
        !game
            .state
            .trace
            .iter()
            .any(|event| event.actor == 0 && event.stage == Stage::GoodsTakeBody)
    );
}

fn normal_until(game: &mut Game, predicate: impl Fn(&Game) -> bool) {
    normal_until_avoiding(
        game,
        predicate,
        &[
            "forest",
            "occupation",
            "day_laborer",
            "starting_player",
            "spielefest",
        ],
    );
}
fn normal_until_avoiding(game: &mut Game, predicate: impl Fn(&Game) -> bool, reserved: &[&str]) {
    for _ in 0..800 {
        if predicate(game) {
            return;
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(command, Command::Place { player, space, .. }
                if *player != 0 && !reserved.contains(&space.as_str()))
            })
            .or_else(|| game.recommend())
            .expect("normal game has a legal continuation");
        apply(game, command);
    }
    panic!("normal Ö game did not reach its next boundary");
}
fn owner_ready(game: &Game) -> bool {
    game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}

#[test]
fn o_spielefest_normal_e_o_deal_actual_visit_save_retry_undo_and_public_record() {
    let safe = [
        CardId::WellBuilder,
        CardId::Woodcutter,
        CardId::FieldWorker,
        CardId::ReedCollector,
        CardId::WoodCollector,
        CardId::ClayWorker,
        CardId::Fisherman,
        CardId::BerryPicker,
        CardId::SeasonalWorker,
        CardId::HedgeKeeper,
    ];
    let seed = 68;
    let mut game = Game::with_decks(seed, 1, vec![cards::Deck::E, cards::Deck::O]).unwrap();
    let occupations: Vec<_> = game
        .state
        .card_table
        .hand(0)
        .unwrap()
        .iter()
        .copied()
        .filter(|card| safe.contains(card))
        .take(3)
        .collect();
    for (index, space) in [
        "forest",
        "occupation",
        "day_laborer",
        "occupation",
        "occupation",
        "starting_player",
    ]
    .into_iter()
    .enumerate()
    {
        normal_until(&mut game, owner_ready);
        let worker = if index % 2 == 0 { 0 } else { 1 };
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker,
                space: space.into(),
            },
        );
        if space == "occupation" || space == "starting_player" {
            let card = if index == 5 {
                CardId::Spielefest
            } else {
                occupations[if index == 4 { 2 } else { (index - 1) / 2 }]
            };
            normal_until(&mut game, |game| {
                game.legal_actions().iter().any(|command| {
                matches!(command, Command::ChooseCard { player: 0, card: offered, .. } if *offered == card)
            })
            });
            apply(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card,
                    cost: cards::CostChoice::Resources,
                },
            );
        }
        finish(&mut game);
    }
    normal_until(&mut game, owner_ready);
    assert_eq!(game.state.round, 4);
    let before = game.state.clone();
    let command = Command::Place {
        player: 0,
        worker: 0,
        space: "spielefest".into(),
    };
    let receipt = game
        .apply("o-normal-spielefest-visit", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("o-normal-spielefest-visit", command).unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(game == restored, "restored Spielefest continuation differs");
    assert_eq!(
        action_spaces::earned_card_action_space_points(&game.state.trace, 0),
        2
    );
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "Spielefest public record replay differs"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Undo did not restore Spielefest state"
    );
}

fn normal_spielefest_with_foreman_food() -> Game {
    let mut game = Game::with_decks(12_461, 1, vec![Deck::E, Deck::K, Deck::O]).unwrap();
    for (space, card) in [
        ("forest", None),
        ("occupation", Some(CardId::BerryPicker)),
        ("day_laborer", None),
        ("occupation", Some(CardId::ClayWorker)),
        ("occupation", Some(CardId::Foreman)),
        ("starting_player", Some(CardId::Spielefest)),
    ] {
        normal_until(&mut game, owner_ready);
        let place = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(command, Command::Place { player: 0, space: offered, .. }
                    if offered == space)
            })
            .expect("normal deal can prepare Spielefest and Foreman");
        apply(&mut game, place);
        if let Some(card) = card {
            let choose = Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            };
            normal_until(&mut game, |game| game.legal_actions().contains(&choose));
            apply(&mut game, choose);
        }
        finish(&mut game);
    }
    normal_until(&mut game, |game| {
        game.state.round == 4
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Foreman)
            })
    });
    let timing = game.timing_observation().unwrap();
    let foreman = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Foreman)
        .unwrap();
    assert!(
        matches!(&foreman.effect, TimingEffect::PlaceGoodsOnActionSpace { goods: placed, spaces, .. }
        if placed == &goods(&[(Good::Food, 1)]) && spaces.iter().any(|space| space == "spielefest"))
    );
    let choose = Command::ChooseEffectOption {
        player: timing.player,
        key: foreman.key,
        option: EffectOption::ActionSpace {
            space: "spielefest".into(),
        },
    };
    assert!(game.legal_actions().contains(&choose));
    apply(&mut game, choose);
    normal_until(&mut game, |game| {
        owner_ready(game) && game.timing_observation().is_none()
    });
    let space = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "spielefest")
        .unwrap();
    assert_eq!(space.accumulation, goods(&[(Good::Food, 1)]));
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        matches!(&event.result, Some(rounds::LifecycleResult::ActionSpaceGoodsPlacement { goods: placed, space })
            if placed == &goods(&[(Good::Food, 1)]) && space == "spielefest")
    }));
    game.validate().unwrap();
    game
}

#[test]
fn o_spielefest_foreman_food_keeps_fixed_points_and_collects_goods_after_the_fee() {
    let prepared = normal_spielefest_with_foreman_food();
    assert!(
        !prepared.state.players[0]
            .inventory
            .contains_key(&Good::Food)
    );
    for visitor in [0, 1] {
        let mut game = prepared.clone();
        if visitor == 1 {
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "forest".into(),
                },
            );
            finish(&mut game);
        }
        let visit = Command::Place {
            player: visitor,
            worker: 0,
            space: "spielefest".into(),
        };
        assert!(game.legal_actions().contains(&visit));
        if visitor == 1 {
            let mut unfunded = game.clone();
            unfunded.state.players[visitor]
                .inventory
                .remove(&Good::Food);
            let before = unfunded.clone();
            assert!(!unfunded.legal_actions().contains(&visit));
            assert!(
                unfunded
                    .apply("foreman-food-cannot-fund-visit", visit.clone())
                    .is_err()
            );
            assert!(unfunded == before, "unfunded visit changed the game");

            let mut single_food = game.clone();
            single_food.state.players[visitor]
                .inventory
                .insert(Good::Food, 1);
            apply(&mut single_food, visit.clone());
            normal_until(&mut single_food, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::ActionUseBody)
            });
            assert!(
                !single_food.state.players[visitor]
                    .inventory
                    .contains_key(&Good::Food)
            );
            assert_eq!(
                action_spaces::earned_card_action_space_points(&single_food.state.trace, visitor),
                0
            );
            finish(&mut single_food);
            assert_eq!(
                single_food.state.players[visitor]
                    .inventory
                    .get(&Good::Food),
                Some(&1)
            );
            assert_eq!(
                action_spaces::earned_card_action_space_points(&single_food.state.trace, visitor),
                2
            );
        }
        let before = game.state.clone();
        let visitor_food = before.players[visitor]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        let owner_food = before.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        let receipt = game
            .apply("foreman-spielefest-visit", visit.clone())
            .unwrap();
        assert_eq!(
            game.apply("foreman-spielefest-visit", visit.clone())
                .unwrap(),
            receipt
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        restored.validate().unwrap();
        finish(&mut game);
        finish(&mut restored);
        assert!(
            game == restored,
            "Foreman food visit changed after save/load"
        );
        assert_eq!(
            action_spaces::earned_card_action_space_points(&game.state.trace, visitor),
            2
        );
        assert_eq!(
            game.state.players[visitor]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            visitor_food + u32::from(visitor == 0)
        );
        if visitor == 1 {
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                owner_food + 1
            );
        }
        let events: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| event.actor == visitor && event.space == "spielefest")
            .collect();
        for stage in [
            Stage::ActionUseBody,
            Stage::GoodsTakeBody,
            Stage::GoodsReceiveBody,
        ] {
            assert_eq!(
                events.iter().filter(|event| event.stage == stage).count(),
                1,
                "one {stage:?} per visit"
            );
        }
        let taken = events
            .iter()
            .find(|event| event.stage == Stage::GoodsTakeBody)
            .unwrap();
        assert_eq!(taken.goods.len(), 1);
        assert_eq!(taken.goods[0].goods, goods(&[(Good::Food, 1)]));
        assert!(
            matches!(&taken.goods[0].from, GoodsSource::ActionSpace { space } if space == "spielefest")
        );
        let body_command = game
            .ledger
            .iter()
            .position(|entry| {
                entry.transition.events.iter().any(|event| {
                    event.actor == visitor
                        && event.space == "spielefest"
                        && event.stage == Stage::ActionUseBody
                })
            })
            .unwrap();
        if visitor == 1 {
            let fee_command = game.ledger.iter().position(|entry| {
                entry.transition.lifecycle_events.iter().any(|event| {
                    matches!(&event.subject, Some(rounds::LifecycleSubject::ActionSpaceFee { fee }) if fee.space == "spielefest")
                        && matches!(&event.result, Some(rounds::LifecycleResult::PlayerTransfer { recipient: 0, goods: paid }) if paid == &goods(&[(Good::Food, 1)]))
                })
            }).unwrap();
            assert!(
                fee_command < body_command,
                "visitor fee precedes the point-awarding body"
            );
        }
        let completed = game.clone();
        game.apply("foreman-spielefest-visit", visit).unwrap();
        assert!(
            game == completed,
            "retry awarded Foreman food or points twice"
        );
        game.validate().unwrap();
        assert!(
            game.record().replay().unwrap().game().state == game.state,
            "Foreman food visit public replay differs"
        );
        apply(&mut game, Command::Undo { player: visitor });
        assert!(
            game.state == before,
            "Undo did not restore Foreman food and points"
        );
    }
}

fn coffee_fixture() -> Game {
    let coffee = CardId::try_from(105013).unwrap();
    let mut game = Game::new(2, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![coffee, CardId::Spices, CardId::MadonnaStatue],
        vec![CardId::Lasso],
        vec![CardId::Taster],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Clay, 1), (Good::Stone, 1)]);
    assert!(
        game.state
            .card_table
            .prepare_play(
                0,
                coffee,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                None,
                1
            )
            .is_err()
    );
    game.state.players[0].inventory.insert(Good::Stone, 2);
    for card in [coffee, CardId::Spices] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, id).unwrap();
        game.create_card_action_space(0, card, id).unwrap();
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    game
}
fn next_round_ready(game: &Game) -> bool {
    game.state.round == 2
        && game.state.phase == Phase::Work
        && game.state.lifecycle.is_empty()
        && game.state.pending.is_none()
}

#[test]
fn o_coffee_paid_second_stone_and_actual_food_for_visitor_and_owner() {
    for visitor in [0, 1] {
        let mut game = coffee_fixture();
        game.state.current_player = Some(visitor);
        apply(
            &mut game,
            Command::Place {
                player: visitor,
                worker: 1,
                space: "coffee_house".into(),
            },
        );
        finish(&mut game);
        assert_eq!(
            game.state.players[visitor].inventory,
            goods(&[(Good::Food, if visitor == 0 { 2 } else { 1 })])
        );
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Food, if visitor == 0 { 2 } else { 1 })])
        );
    }
}

#[test]
fn o_coffee_next_round_uses_exact_visitor_and_survives_returned_source() {
    let mut game = coffee_fixture();
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 1,
            space: "coffee_house".into(),
        },
    );
    finish(&mut game);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::MadonnaStatue,
            &game.state.players[0].inventory,
            cards::CostChoice::ReturnImprovements {
                cards: vec![CardId::try_from(105013).unwrap(), CardId::Spices],
            },
            None,
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    normal_until(&mut game, next_round_ready);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.round_starting_player, 0);
    let before = game.clone();
    assert!(
        game.apply(
            "coffee-wrong-worker",
            Command::Place {
                player: 1,
                worker: 0,
                space: "forest".into(),
            }
        )
        .is_err()
    );
    assert!(game == before, "failed Coffee command changed the game");
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 1,
            space: "forest".into(),
        },
    );
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(0));
    apply(&mut game, Command::Undo { player: 1 });
    assert!(game.state == before, "Coffee Undo did not restore state");
}

#[test]
fn o_coffee_optional_priority_lasso_pair_then_taster_resumes_original_starting_player() {
    let mut game = coffee_fixture();
    game.state.players[1].inventory = goods(&[(Good::Reed, 1)]);
    let lasso = game
        .state
        .card_table
        .prepare_play(
            1,
            CardId::Lasso,
            &game.state.players[1].inventory,
            cards::CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    let lasso_id = game.allocate_id().unwrap();
    game.state.card_table.commit_play(lasso, lasso_id).unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            2,
            CardId::Taster,
            &game.state.players[2].inventory,
            cards::CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    game.state.players[2].inventory = goods(&[(Good::Food, 1)]);
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 1,
            space: "coffee_house".into(),
        },
    );
    finish(&mut game);
    normal_until(&mut game, |game| {
        game.state.round == 2
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Taster)
            })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Taster)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 2, key });
    normal_until(&mut game, next_round_ready);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.starting_player, 0);
    let mut declined = game.clone();
    let before_decline = declined.state.clone();
    let decline = Command::DeclineCoffeePriority { player: 1 };
    assert!(declined.legal_actions().contains(&decline));
    let accepted = declined.apply("coffee-decline", decline.clone()).unwrap();
    let once = declined.clone();
    assert_eq!(declined.apply("coffee-decline", decline).unwrap(), accepted);
    assert!(declined == once, "Coffee decline retry changed state");
    assert_eq!(declined.state.current_player, Some(2));
    assert_eq!(declined.early_work_turn_player(), Some(2));
    let mut restored: Game =
        serde_json::from_value(serde_json::to_value(&declined).unwrap()).unwrap();
    for copy in [&mut declined, &mut restored] {
        apply(
            copy,
            Command::Place {
                player: 2,
                worker: 0,
                space: "day_laborer".into(),
            },
        );
        finish(copy);
        assert_eq!(copy.state.current_player, Some(0));
    }
    assert!(
        declined == restored,
        "declined Coffee continuation changed after save"
    );
    let mut undone = once;
    apply(&mut undone, Command::Undo { player: 1 });
    assert!(
        undone.state == before_decline,
        "Coffee decline Undo changed queued Taster"
    );
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 1,
            space: "forest".into(),
        },
    );
    normal_until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::Handoff)
    });
    let second = Command::Place {
        player: 1,
        worker: 0,
        space: "sheep".into(),
    };
    assert!(
        game.legal_actions().contains(&second),
        "Coffee visitor can use Lasso's second family placement"
    );
    apply(&mut game, second);
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(2));
    apply(
        &mut game,
        Command::Place {
            player: 2,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(0));
    assert_eq!(game.state.starting_player, 0);
}

#[test]
fn o_coffee_expired_guest_cannot_pass_priority_to_next_round_guest_at_same_index() {
    let mut game = coffee_fixture();
    game.state.players[1].guest_workers = vec![
        GuestWorker {
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            use_decision: worker_availability::GuestUseDecision::Accepted,
            round: 1,
            space: None,
        },
        GuestWorker {
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            use_decision: worker_availability::GuestUseDecision::Accepted,
            round: 2,
            space: None,
        },
    ];
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 1,
            guest: 0,
            space: "coffee_house".into(),
        },
    );
    finish(&mut game);
    normal_until(&mut game, next_round_ready);
    assert_eq!(game.state.players[1].guest_workers.len(), 1);
    assert_eq!(game.state.players[1].guest_workers[0].round, 2);
    assert_eq!(game.state.current_player, Some(0));
}

#[test]
fn o_coffee_normal_e_o_deal_earned_priority_save_retry_undo_and_public_record() {
    let seed = 2;
    let mut game = Game::with_decks(seed, 1, vec![cards::Deck::E, cards::Deck::O]).unwrap();
    let reserved = [
        "p5_reed_stone_wood",
        "clay_pit",
        "starting_player",
        "coffee_house",
    ];
    for (index, space) in [
        "p5_reed_stone_wood",
        "clay_pit",
        "p5_reed_stone_wood",
        "starting_player",
        "coffee_house",
        "grain_seeds",
    ]
    .into_iter()
    .enumerate()
    {
        normal_until_avoiding(&mut game, owner_ready, &reserved);
        let worker = if index < 4 {
            index % 2
        } else {
            if index == 4 { 1 } else { 0 }
        };
        let space = if index == 5 {
            game.legal_actions()
                .iter()
                .find_map(|command| match command {
                    Command::Place {
                        player: 0,
                        worker: 0,
                        space,
                    } if [
                        "forest",
                        "clay_pit",
                        "reed_bank",
                        "fishing",
                        "day_laborer",
                        "grain_seeds",
                        "p5_reed_stone_wood",
                    ]
                    .contains(&space.as_str()) =>
                    {
                        Some(space.clone())
                    }
                    _ => None,
                })
                .unwrap()
        } else {
            space.into()
        };
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker,
                space: space.clone(),
            },
        );
        if index == 3 {
            normal_until_avoiding(
                &mut game,
                |game| {
                    game.legal_actions().iter().any(|command| {
                        matches!(
                            command,
                            Command::ChooseCard {
                                player: 0,
                                card: CardId::CoffeeHouse,
                                ..
                            }
                        )
                    })
                },
                &reserved,
            );
            apply(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card: CardId::CoffeeHouse,
                    cost: cards::CostChoice::Resources,
                },
            );
        }
        finish(&mut game);
    }
    normal_until_avoiding(
        &mut game,
        |game| owner_ready(game) && game.state.round == 4,
        &reserved,
    );
    assert_eq!(game.early_work_turn_player(), Some(0));
    let decline = Command::DeclineCoffeePriority { player: 0 };
    assert!(game.legal_actions_for(0).unwrap().contains(&decline));
    assert!(
        !game
            .legal_actions_for(1)
            .unwrap()
            .iter()
            .any(|command| matches!(command, Command::DeclineCoffeePriority { .. }))
    );
    let mut declined = game.clone();
    let before_decline = declined.clone();
    assert!(
        declined
            .apply(
                "coffee-wrong-decline",
                Command::DeclineCoffeePriority { player: 1 }
            )
            .is_err()
    );
    assert!(
        declined == before_decline,
        "foreign Coffee decline changed state"
    );
    let accepted = declined
        .apply("coffee-normal-decline", decline.clone())
        .unwrap();
    let once = declined.clone();
    assert_eq!(
        declined
            .apply("coffee-normal-decline", decline.clone())
            .unwrap(),
        accepted
    );
    assert!(declined == once, "Coffee decline retry changed state");
    assert_eq!(declined.early_work_turn_player(), None);
    assert_eq!(declined.state.current_player, Some(0));
    assert!(declined.apply("coffee-stale-decline", decline).is_err());
    assert!(declined == once, "stale Coffee decline changed state");
    let restored: Game = serde_json::from_value(serde_json::to_value(&declined).unwrap()).unwrap();
    restored.validate().unwrap();
    assert!(restored == declined, "Coffee decline save differs");
    assert!(
        declined.record().replay().unwrap().game().state == declined.state,
        "Coffee decline public replay differs"
    );
    apply(&mut declined, Command::Undo { player: 0 });
    assert!(
        declined.state == before_decline.state,
        "Coffee decline Undo did not restore priority"
    );
    let before = game.state.clone();
    let command = Command::Place {
        player: 0,
        worker: 1,
        space: "forest".into(),
    };
    let receipt = game
        .apply("o-normal-coffee-priority", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("o-normal-coffee-priority", command).unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(game == restored, "saved Coffee continuation differs");
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "Coffee replay differs"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before, "Coffee Undo did not restore state");
}

fn neutrality_fixture(round: u8) -> Game {
    let mut game = Game::new(20, 0).unwrap();
    let neutral = CardId::try_from(105016).unwrap();
    cards::card(neutral).unwrap();
    game.state.round = round;
    game.state.card_table = CardTable::new([
        vec![
            neutral,
            CardId::Woodcutter,
            CardId::WellBuilder,
            CardId::Taster,
            CardId::CoffeeHouse,
            CardId::Spices,
            CardId::MadonnaStatue,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in [CardId::Woodcutter, CardId::WellBuilder] {
        let ready = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &Inventory::new(),
                cards::CostChoice::Resources,
                Some(0),
                round,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, event).unwrap();
    }
    game.state.players[0].inventory = goods(&[
        (Good::Food, 10),
        (Good::Wood, 1),
        (Good::Clay, 1),
        (Good::Stone, 2),
    ]);
    game
}
fn play_neutrality(game: &mut Game, worker: usize) {
    game.state.current_player = Some(0);
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: "starting_player".into(),
        },
    );
    normal_until(game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseCard { player:0, card, .. } if *card == CardId::try_from(105016).unwrap()))
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card: CardId::try_from(105016).unwrap(),
            cost: cards::CostChoice::Resources,
        },
    );
    finish(game);
}
#[test]
fn o_neutrality_next_round_counts_prior_growth_and_waits_for_opposing_keg_guest() {
    let mut game = neutrality_fixture(5);
    let (farm, _) = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![CellId::new(2, 0).unwrap()],
            stables: vec![],
        })
        .unwrap();
    game.state.players[0].farm = farm;
    game.state.players[0].guest_workers.push(GuestWorker {
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        use_decision: worker_availability::GuestUseDecision::Accepted,
        round: 6,
        space: None,
    });
    game.state.players[4].guest_workers.push(GuestWorker {
        timing: worker_availability::GuestPlacementTiming::AfterOrdinaryPeople,
        use_decision: worker_availability::GuestUseDecision::Accepted,
        round: 6,
        space: None,
    });
    play_neutrality(&mut game, 0);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        0
    );
    game.state.current_player = Some(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    normal_until(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::ChooseFamilyGrowth { player: 0 })
    });
    apply(&mut game, Command::ChooseFamilyGrowth { player: 0 });
    finish(&mut game);
    assert_eq!(game.state.players[0].workers.len(), 3);
    for (card, cost) in [
        (CardId::Spices, cards::CostChoice::Resources),
        (
            CardId::MadonnaStatue,
            cards::CostChoice::ReturnImprovements {
                cards: vec![CardId::Neutrality, CardId::Spices],
            },
        ),
    ] {
        let ready = game
            .state
            .card_table
            .prepare_play(0, card, &game.state.players[0].inventory, cost, None, 5)
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, event).unwrap();
    }
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Neutrality)
    );
    normal_until(&mut game, |game| game.state.round == 6 && owner_ready(game));
    assert!(game.state.players[4].guest_workers[0].space.is_some());
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        3
    );
    assert_eq!(
        game.state.players[0]
            .workers
            .iter()
            .filter(|space| space.is_none())
            .count(),
        3
    );
    assert!(game.state.players[0].guest_workers[0].space.is_none());
    let before = game.state.clone();
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::Place { player: 0, .. }))
        .unwrap();
    let receipt = game.apply("o-neutrality-late", command.clone()).unwrap();
    assert_eq!(game.apply("o-neutrality-late", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(game == restored, "restored Neutrality continuation differs");
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Undo did not restore Neutrality state"
    );
}
#[test]
fn o_neutrality_suppresses_owners_coffee_and_taster_priority_for_only_next_round() {
    let mut game = neutrality_fixture(1);
    for card in [CardId::Taster, CardId::CoffeeHouse] {
        let ready = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                if card == CardId::Taster {
                    Some(0)
                } else {
                    None
                },
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, event).unwrap();
        game.create_card_action_space(0, card, event).unwrap();
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "coffee_house".into(),
        },
    );
    finish(&mut game);
    play_neutrality(&mut game, 1);
    game.state.starting_player = 1;
    normal_until(&mut game, |game| {
        game.state.round == 2
            && game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.current_player, Some(1));
    assert!(game.early_work_turn_player().is_none());
    assert!(matches!(
        game.worker_availability(0, 0).unwrap(),
        worker_availability::WorkerAvailability::WaitingForEarlierPeople
    ));
    game.state.round = 3;
    assert!(game.worker_availability(0, 0).unwrap().is_available());
}
#[test]
fn o_neutrality_last_round_has_no_immediate_bonus() {
    let mut game = neutrality_fixture(14);
    play_neutrality(&mut game, 0);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        0
    );
}

#[test]
fn o_neutrality_normal_e_o_deal_delayed_round_save_retry_undo_and_public_record() {
    let safe = [
        CardId::WellBuilder,
        CardId::Woodcutter,
        CardId::FieldWorker,
        CardId::ReedCollector,
        CardId::WoodCollector,
        CardId::ClayWorker,
        CardId::Fisherman,
        CardId::BerryPicker,
        CardId::SeasonalWorker,
        CardId::HedgeKeeper,
    ];
    let seed = 104;
    let mut game = Game::with_decks(seed, 1, vec![cards::Deck::E, cards::Deck::O]).unwrap();
    let occupations: Vec<_> = game
        .state
        .card_table
        .hand(0)
        .unwrap()
        .iter()
        .copied()
        .filter(|card| safe.contains(card))
        .take(2)
        .collect();
    for (index, space) in [
        "forest",
        "occupation",
        "day_laborer",
        "occupation",
        "starting_player",
    ]
    .into_iter()
    .enumerate()
    {
        normal_until(&mut game, owner_ready);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: index % 2,
                space: space.into(),
            },
        );
        if index == 1 || index == 3 || index == 4 {
            let card = if index == 4 {
                CardId::Neutrality
            } else {
                occupations[(index - 1) / 2]
            };
            normal_until(&mut game, |game| {
                game.legal_actions().iter().any(|command| matches!(command,Command::ChooseCard {player:0,card:offered,..} if *offered==card))
            });
            apply(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card,
                    cost: cards::CostChoice::Resources,
                },
            );
        }
        finish(&mut game);
    }
    normal_until(&mut game, owner_ready);
    assert_eq!(game.state.round, 3);
    let command=game.legal_actions().into_iter().find(|command| matches!(command,Command::Place {player:0,worker:1,space} if ["forest","clay_pit","reed_bank","fishing","grain_seeds","day_laborer"].contains(&space.as_str()))).unwrap();
    apply(&mut game, command);
    finish(&mut game);
    normal_until(&mut game, |game| game.state.round == 4 && owner_ready(game));
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        2
    );
    assert!(
        game.state
            .players
            .iter()
            .skip(1)
            .all(|player| player.workers.iter().all(Option::is_some))
    );
    let before = game.state.clone();
    let command=game.legal_actions().into_iter().find(|command| matches!(command,Command::Place {player:0,worker:0,space} if ["forest","clay_pit","reed_bank","fishing","grain_seeds","day_laborer"].contains(&space.as_str()))).unwrap();
    let receipt = game
        .apply("o-normal-neutrality-late", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("o-normal-neutrality-late", command).unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(game == restored, "restored Neutrality continuation differs");
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "Neutrality public replay differs"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Undo did not restore Neutrality state"
    );
}

#[test]
fn o_family_singers_printed_definition_is_executable() {
    let card = CardId::try_from(105009).unwrap();
    let definition = cards::card(card).expect("Family Singers is executable");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(cards::metadata(card).min_players, Some(1));
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(
        definition.modifiers,
        vec![cards::Modifier::CardWorkerPlacement {
            points: 1,
            food_cost: None
        }]
    );
}

fn family_singers_fixture() -> Game {
    let card = CardId::try_from(105009).unwrap();
    cards::card(card).unwrap();
    let mut game = Game::new(33, 0).unwrap();
    game.state.card_table = CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
    let ready = game
        .state
        .card_table
        .prepare_play(
            0,
            card,
            &Inventory::new(),
            cards::CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(ready, event).unwrap();
    game
}
fn sing(player: usize, worker: usize) -> Command {
    serde_json::from_value(serde_json::json!({"type":"place_person_on_card","player":player,"worker":{"kind":"family","index":worker},"card":"105009"})).unwrap()
}
#[test]
fn o_family_singers_real_family_placement_has_public_source_points_retry_and_undo() {
    let mut game = family_singers_fixture();
    let before = game.state.clone();
    let receipt = game.apply("o-sing", sing(0, 0)).unwrap();
    assert_eq!(game.apply("o-sing", sing(0, 0)).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(
        game == restored,
        "saved Family Singers continuation differs"
    );
    assert!(!game.worker_availability(0, 0).unwrap().is_available());
    assert!(game.worker_availability(0, 1).unwrap().is_available());
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        1
    );
    let placements: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            matches!(
                event.subject,
                Some(LifecycleSubject::CardWorkerPlacement { .. })
            )
        })
        .collect();
    assert_eq!(placements.len(), 3);
    assert_eq!(
        placements
            .iter()
            .map(|event| event.boundary)
            .collect::<Vec<_>>(),
        vec![Some(Boundary::Before), None, Some(Boundary::After)]
    );
    let activation = game
        .state
        .card_table
        .activation(CardId::FamilySingers)
        .unwrap();
    for event in placements {
        assert_eq!(event.operation.target, "worker-place");
        assert_eq!(event.actor, Some(0));
        assert!(
            matches!(event.subject, Some(LifecycleSubject::CardWorkerPlacement { source, person: WorkerIdentity::Family { index: 0 } })
            if source.card() == CardId::FamilySingers && source.user() == 0 && source.activation_event_id() == activation.event_id)
        );
    }
    let results: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| event.boundary.is_none())
        .filter_map(|event| event.result.as_ref())
        .map(|result| serde_json::to_value(result).unwrap())
        .filter(|result| result["type"] == "card_worker_placement")
        .collect();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["source"]["kind"], "physical");
    assert_eq!(results[0]["source"]["source"]["card"], "105009");
    assert_eq!(results[0]["source"]["source"]["owner"], 0);
    assert_eq!(
        results[0]["person"],
        serde_json::json!({"kind":"family","index":0})
    );
    let public = game.observe(1).unwrap();
    assert!(
        matches!(public.worker_availability[0][0], worker_availability::WorkerAvailability::PlacedOnCard {source} if source.card == CardId::try_from(105009).unwrap() && source.owner == 0)
    );
    assert!(public.lifecycle_trace.iter().any(|event| matches!(
        event.result,
        Some(LifecycleResult::CardWorkerPlacement {
            person: WorkerIdentity::Family { index: 0 },
            ..
        })
    )));
    assert!(game.state.trace.is_empty());
    assert!(game.state.players[0].workers[0].is_none());
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before, "Family Singers Undo differs");
}
#[test]
fn o_family_singers_ongoing_next_round_excludes_board_count_but_preserves_family_size() {
    let mut game = family_singers_fixture();
    for worker in 0..2 {
        game.state.current_player = Some(0);
        apply(&mut game, sing(0, worker));
        finish(&mut game);
    }
    game.capture_work_phase_end();
    assert!(game.state.work_phase_facts.players[0].spaces.is_empty());
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(game.calculate_outcome().scores[0].family, 6);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        2
    );
    normal_until(&mut game, next_round_ready);
    assert!(game.worker_availability(0, 0).unwrap().is_available());
    assert!(game.worker_availability(0, 1).unwrap().is_available());
    apply(&mut game, sing(0, 0));
    finish(&mut game);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        3
    );
    for round in 3..=4 {
        normal_until(&mut game, |game| {
            game.state.round == round && owner_ready(game)
        });
    }
    apply(&mut game, sing(0, 0));
    finish(&mut game);
    normal_until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(game.feeding_observation().unwrap().required, 4);
    assert_eq!(game.calculate_outcome().scores[0].family, 6);
}

#[test]
fn o_family_singers_wrong_owner_and_untyped_person_command_are_atomic() {
    let mut game = family_singers_fixture();
    game.state.current_player = Some(1);
    let before = game.clone();
    assert!(game.apply("o-sing-other", sing(1, 0)).is_err());
    assert!(
        game == before,
        "invalid Family Singers placement mutated game"
    );
    assert!(
        serde_json::from_value::<Command>(
            serde_json::json!({"type":"place_person_on_card","player":0,"worker":0,"card":"105009"})
        )
        .is_err()
    );
}

#[test]
fn o_family_singers_normal_e_o_deal_card_turn_save_retry_undo_and_public_record() {
    let card = CardId::FamilySingers;
    let seed = 10;
    let mut game = Game::with_decks(seed, 1, vec![cards::Deck::E, cards::Deck::O]).unwrap();
    for (worker, space) in ["forest", "occupation"].into_iter().enumerate() {
        normal_until(&mut game, owner_ready);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker,
                space: space.into(),
            },
        );
        if space == "occupation" {
            normal_until(&mut game, |game| {
                game.legal_actions().iter().any(|command|matches!(command,Command::ChooseCard {player:0,card:offered,..} if *offered==card))
            });
            apply(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card,
                    cost: cards::CostChoice::Resources,
                },
            );
        }
        finish(&mut game);
    }
    normal_until(&mut game, |game| game.state.round == 2 && owner_ready(game));
    let before = game.state.clone();
    let command = Command::PlacePersonOnCard {
        player: 0,
        worker: WorkerRef::Family { index: 0 },
        card,
    };
    assert!(game.legal_actions_for(0).unwrap().contains(&command));
    let receipt = game
        .apply("o-normal-family-singers", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("o-normal-family-singers", command).unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(
        game == restored,
        "saved Family Singers continuation differs"
    );
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        1
    );
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "Family Singers replay differs"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before, "Family Singers Undo differs");
}

#[test]
fn o_waltzer_printed_contract() {
    let id = CardId::try_from(105010).unwrap();
    let definition = cards::card(id).expect("Waltzer must have its printed definition");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(3));
    assert_eq!(cards::metadata(id).deck, Some(cards::Deck::O));
    assert!(matches!(
        definition.cost,
        cards::CardCost::OccupationActionFee
    ));
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(
        definition.modifiers,
        vec![cards::Modifier::SameBoardPersonPair]
    );
}

fn waltzer_fixture() -> Game {
    let mut game = Game::new(36, 0).unwrap();
    let card = CardId::try_from(105010).unwrap();
    game.state.card_table = CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            card,
            &Inventory::new(),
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
    game
}
fn waltzer_first_handoff(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    normal_until(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::Handoff)
    });
}
#[test]
fn o_waltzer_second_real_family_preserves_two_actions_save_retry_undo_and_handoff() {
    let mut game = waltzer_fixture();
    let before = game.state.clone();
    waltzer_first_handoff(&mut game);
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "clay_pit".into(),
    };
    assert!(game.legal_actions().contains(&second));
    let receipt = game.apply("waltzer-second", second.clone()).unwrap();
    assert_eq!(game.apply("waltzer-second", second).unwrap(), receipt);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut saved);
    assert!(game == saved, "Waltzer save continuation differs");
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(
        game.state.players[0].workers,
        vec![Some("forest".into()), Some("clay_pit".into())]
    );
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 2), (Good::Wood, 3), (Good::Clay, 1)])
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|e| e.actor == 0 && e.stage == Stage::ActionUseEnd)
            .count(),
        2
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Waltzer Undo did not restore both turns"
    );
}
#[test]
fn o_waltzer_nonadjacent_other_board_and_unknown_guest_second_are_atomic() {
    let mut game = waltzer_fixture();
    waltzer_first_handoff(&mut game);
    for space in ["reed_bank", "grain_seeds", "day_laborer"] {
        let before = game.clone();
        assert!(
            game.apply(
                "bad-pair",
                Command::Place {
                    player: 0,
                    worker: 1,
                    space: space.into()
                }
            )
            .is_err()
        );
        assert!(game == before, "failed Waltzer command changed the game");
    }
    let before = game.clone();
    assert!(
        game.apply(
            "bad-guest",
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: "clay_pit".into()
            }
        )
        .is_err()
    );
    assert!(game == before, "failed Waltzer command changed the game");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "clay_pit".into(),
        },
    );
    normal_until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::WorkerPlaceBody)
    });
    game.state.card_table = CardTable::new([vec![], vec![], vec![], vec![], vec![]]).unwrap();
    let before = game.clone();
    assert!(
        game.apply("source-lost-before-body", Command::Advance)
            .is_err()
    );
    assert!(game == before, "failed Waltzer command changed the game");
}

#[test]
fn o_waltzer_first_layout_draw_is_single_actual_fact_and_does_not_touch_unplayed_rng() {
    let mut game = waltzer_fixture();
    let untouched = game.state.card_random;
    let card = CardId::Waltzer;
    let source = game.state.card_table.activation(card).unwrap();
    assert!(game.green_action_layout().is_none());
    assert_eq!(game.state.card_random, untouched);
    game.queue_green_action_layout(card, source.event_id, 0)
        .unwrap();
    let queued = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .clone();
    game.queue_green_action_layout(card, source.event_id, 0)
        .unwrap();
    assert_eq!(game.state.lifecycle.len(), 1);
    assert_eq!(
        game.state.lifecycle.front().unwrap().event.operation,
        queued
    );
    assert_eq!(game.state.card_random, untouched);
    let before: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let mut restored = before;
    let receipt = game.apply("waltzer-layout", Command::Advance).unwrap();
    assert_eq!(
        game.apply("waltzer-layout", Command::Advance).unwrap(),
        receipt
    );
    apply(&mut restored, Command::Advance);
    assert!(
        game.state == restored.state,
        "Waltzer layout save continuation differs"
    );
    assert_ne!(game.state.card_random, untouched);
    let layout = game.green_action_layout().unwrap().clone();
    assert_eq!(layout.iter().collect::<BTreeSet<_>>().len(), 6);
    let rng = game.state.card_random;
    game.queue_green_action_layout(card, source.event_id, 0)
        .unwrap();
    assert_eq!(game.state.card_random, rng);
    assert!(game.state.lifecycle.is_empty());
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|e| matches!(e.result, Some(LifecycleResult::BoardActionLayout { .. })))
            .count(),
        1
    );
    assert!(
        game.observe(1)
            .unwrap()
            .lifecycle_trace
            .iter()
            .any(|e| matches!(e.result, Some(LifecycleResult::BoardActionLayout { .. })))
    );
}
#[test]
fn o_waltzer_normal_e_o_deal_replays_actual_layout_and_two_turns_with_undo() {
    let seed = 0;
    let mut game = Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::O]).unwrap();
    let untouched = game.state.card_random;
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    normal_until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    assert_eq!(game.state.card_random, untouched);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Waltzer,
            cost: cards::CostChoice::Resources,
        },
    );
    normal_until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::CardBody)
    });
    assert_eq!(game.state.card_random, untouched);
    assert!(game.undo.is_some());
    apply(&mut game, Command::Advance);
    assert_eq!(game.state.card_random, untouched);
    assert!(game.green_action_layout().is_none());
    assert!(game.undo.is_some());
    let draw = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .clone();
    let source = game.state.card_table.activation(CardId::Waltzer).unwrap();
    assert_eq!(draw.target, "card-random-draw");
    assert_ne!(draw.event_id, source.event_id);
    assert_eq!(draw.parent_event_id, Some(source.event_id));
    let accepted = game
        .apply("actual-waltzer-layout", Command::Advance)
        .unwrap();
    assert_eq!(
        game.apply("actual-waltzer-layout", Command::Advance)
            .unwrap(),
        accepted
    );
    assert!(game.undo.is_none());
    assert_ne!(game.state.card_random, untouched);
    assert_eq!(accepted.lifecycle_events.len(), 1);
    assert!(matches!(accepted.lifecycle_events[0].result,
        Some(LifecycleResult::BoardActionLayout { source: actual, .. })
            if actual.card == CardId::Waltzer && actual.event_id == source.event_id));
    let before_failed_undo = game.clone();
    assert!(
        game.apply("cannot-undo-waltzer-layout", Command::Undo { player: 0 })
            .is_err()
    );
    assert!(
        game == before_failed_undo,
        "closed draw Undo changed the game"
    );
    finish(&mut game);
    let layout = game.green_action_layout().unwrap().clone();
    normal_until_avoiding(
        &mut game,
        |g| g.state.round == 2 && owner_ready(g),
        &["forest", "clay_pit"],
    );
    let before = game.state.clone();
    waltzer_first_handoff(&mut game);
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "clay_pit".into(),
    };
    let receipt = game.apply("normal-waltzer-second", second.clone()).unwrap();
    assert_eq!(
        game.apply("normal-waltzer-second", second).unwrap(),
        receipt
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut saved);
    assert!(game == saved, "Waltzer save continuation differs");
    assert_eq!(game.green_action_layout().unwrap(), &layout);
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "Waltzer public replay differs"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Waltzer Undo did not restore both turns"
    );
}
