use super::*;
fn pilgrim() -> CardId {
    CardId::try_from(108045).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("pilgrim-{}", game.ledger.len()), command)
        .unwrap();
}
fn activate(game: &mut Game, player: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            player,
            card,
            &goods(&[(Good::Food, 30), (Good::Wood, 30)]),
            CostChoice::Resources,
            fee,
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}
fn fixture() -> Game {
    let mut game = Game::new(11, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![pilgrim()], vec![], vec![], vec![], vec![]]).unwrap();
    activate(&mut game, 0, pilgrim());
    game.state.players[0].inventory.clear();
    game.state.phase = Phase::RoundStart;
    game.state.round = 2;
    game.state.pending = None;
    game.state.current_player = Some(0);
    let operation = game.operation("round", None).unwrap();
    game.state.round_context.round_id = operation.event_id;
    game.state.lifecycle = std::collections::VecDeque::from([LifecycleStep::new(
        Phase::RoundStart,
        2,
        &operation,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    )]);
    game.refresh_lifecycle_state();
    game
}
fn until_offer(game: &mut Game) {
    for _ in 0..50 {
        if game
            .timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == pilgrim()))
        {
            return;
        }
        if let Some(t) = game.timing_observation() {
            apply(game, Command::FinishTiming { player: t.player });
        } else {
            apply(game, Command::Advance);
        }
    }
    panic!("Pilgrim round-start offer missing");
}
#[test]
fn g_pilgrim_printed_definition_has_two_food_before_ordinary_payment() {
    let card = cards::card(pilgrim()).expect("Pilgrim executes");
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.self_before_payment_receipt, goods(&[(Good::Food, 2)]));
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
    assert_eq!(cards::metadata(pilgrim()).min_players, Some(1));
}
#[test]
fn g_pilgrim_zero_stock_offers_one_joint_choice_for_both_rewards() {
    let mut game = fixture();
    until_offer(&mut game);
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == pilgrim())
        .unwrap();
    let TimingEffect::ChooseReceive { options } = &choice.effect else {
        panic!("joint receipts required")
    };
    assert_eq!(options.len(), 9);
    for good in [Good::Wood, Good::Clay, Good::Reed, Good::Stone] {
        assert!(options.contains(&goods(&[(good, 1)])));
        assert!(options.contains(&goods(&[(good, 1), (Good::Food, 1)])));
    }
    assert!(options.contains(&goods(&[(Good::Food, 1)])));
}
fn finish_queue(game: &mut Game) {
    for _ in 0..100 {
        if game.state.lifecycle.is_empty() {
            return;
        }
        let command = if let Some(housing) = game.housing_observation() {
            Command::ChooseHousing {
                player: housing.player,
                plan: housing.recommended,
            }
        } else {
            game.timing_observation()
                .map_or(Command::Advance, |t| Command::FinishTiming {
                    player: t.player,
                })
        };
        apply(game, command);
    }
    panic!("Pilgrim payment did not settle");
}
fn return_command(game: &Game, good: Good, amount: u32) -> Command {
    serde_json::from_value(serde_json::json!({"type":"return_personal_good", "player":0,"source":game.state.card_table.rule_source(0,pilgrim()).unwrap(),"good":good,"amount":amount})).expect("Pilgrim personal-stock return is supported")
}
#[test]
fn g_pilgrim_personal_stock_return_is_an_actual_payment_and_restores_other_player_decision() {
    let mut game = fixture();
    game.state.lifecycle.clear();
    game.state.phase = Phase::Work;
    game.state.current_player = Some(1);
    game.state.players[0].inventory = goods(&[(Good::Wood, 3), (Good::Food, 2)]);
    let command = return_command(&game, Good::Wood, 3);
    assert!(game.legal_actions().contains(&command));
    let before = game.state.clone();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("pilgrim-return", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("pilgrim-return", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    saved.apply("pilgrim-return", command).unwrap();
    finish_queue(&mut game);
    finish_queue(&mut saved);
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
    assert_eq!(game.state.current_player, Some(1));
    assert!(game.state.lifecycle_trace.iter().any(|e| e.operation.target=="goods-pay" && e.boundary.is_none() && matches!(&e.result,Some(rounds::LifecycleResult::Payment {goods:paid}) if paid==&goods(&[(Good::Wood,3)]))));
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before);
}
#[test]
fn g_pilgrim_one_round_use_cannot_split_material_then_food() {
    let mut game = fixture();
    until_offer(&mut game);
    let t = game.timing_observation().unwrap();
    let key = t
        .choices
        .iter()
        .find(|c| c.source_card == pilgrim())
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::Receive {
                goods: goods(&[(Good::Stone, 1)]),
            },
        },
    );
    finish_queue(&mut game);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Stone, 1)]));
    let op = game.operation("round", None).unwrap();
    game.state.lifecycle = std::collections::VecDeque::from([LifecycleStep::new(
        Phase::RoundStart,
        2,
        &op,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    )]);
    game.refresh_lifecycle_state();
    finish_queue(&mut game);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
    assert_eq!(
        game.source_uses(
            game.state
                .card_table
                .rule_source(0, pilgrim())
                .unwrap()
                .use_key()
        ),
        1
    );
}
fn progress(game: &mut Game) {
    let command = if let Some(t) = game.timing_observation() {
        t.choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map_or(Command::FinishTiming { player: t.player }, |c| {
                Command::ChooseEffect {
                    player: t.player,
                    key: c.key,
                }
            })
    } else {
        let commands = game.legal_actions();
        commands.iter().find(|c|matches!(c,Command::FinishAction {..}|Command::ChooseTravelingPlayers {..})).cloned()
        .or_else(||commands.iter().find(|c|matches!(c,Command::Place {space,..} if ["forest","reed_bank","fishing","day_laborer","p5_reed_stone_wood","p5_build_room_or_traveling_players","starting_player","p5_wood_4","clay_pit"].contains(&space.as_str()))).cloned())
        .unwrap_or_else(||game.recommend().unwrap())
    };
    apply(game, command);
}
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..900 {
        if ready(game) {
            return;
        }
        assert!(game.state.round <= 2, "short Pilgrim integration");
        progress(game);
    }
    panic!("Pilgrim continuation missing");
}
fn place(game: &mut Game, player: usize, space: &str) {
    until(game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::Place {player:p,space:s,..} if *p==player && s==space))
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c,Command::Place {player:p,space:s,..} if *p==player && s==space))
        .unwrap();
    apply(game, command);
}
#[test]
fn g_pilgrim_therapist_replacement_cancels_own_receipt_or_keeps_original_once_if_unaffordable() {
    for food in [0, 1] {
        let mut game = Game::new(84, 1).unwrap();
        game.state.card_table = CardTable::new([
            vec![CardId::Therapist],
            vec![
                pilgrim(),
                CardId::Woodcutter,
                CardId::Cook,
                CardId::Thatcher,
            ],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate(&mut game, 0, CardId::Therapist);
        activate(&mut game, 1, CardId::Cook);
        activate(&mut game, 1, CardId::Thatcher);
        game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
        game.state.players[1].inventory = goods(&[(Good::Food, food)]);
        place(&mut game, 1, "p5_occupation_or_family_growth");
        let command = Command::ChooseCard {
            player: 1,
            card: pilgrim(),
            cost: CostChoice::Resources,
        };
        until(&mut game, |g| g.legal_actions().contains(&command));
        apply(&mut game, command);
        until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Therapist))
        });
        let t = game.timing_observation().unwrap();
        let key = t
            .choices
            .iter()
            .find(|c| c.source_card == CardId::Therapist)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        until(&mut game, |g| g.occupation_replacement_waiting().is_some());
        let original = game.state.pending.as_ref().unwrap().card_event_id.unwrap();
        let selected = if food == 0 {
            pilgrim()
        } else {
            CardId::Woodcutter
        };
        let command = Command::ChooseCard {
            player: 1,
            card: selected,
            cost: CostChoice::Resources,
        };
        assert!(game.legal_actions().contains(&command));
        if food == 0 {
            let forbidden = Command::ChooseCard {
                player: 1,
                card: CardId::Woodcutter,
                cost: CostChoice::Resources,
            };
            let before = game.clone();
            assert!(game.apply("unfunded-replacement", forbidden).is_err());
            assert_eq!(game, before);
        }
        apply(&mut game, command);
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(
            game.state
                .card_table
                .active_owned(1)
                .unwrap()
                .contains(&selected)
        );
        assert_eq!(
            game.state.players[1]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            if food == 0 { 1 } else { 0 }
        );
        assert_eq!(game.state.lifecycle_trace.iter().filter(|e|e.boundary.is_none() && matches!(&e.result,Some(rounds::LifecycleResult::SelfBeforePaymentReceipt {source,..}) if source.card==pilgrim() && source.card_play_event_id==original)).count(),usize::from(food==0));
    }
}
#[test]
fn g_pilgrim_normal_deal_before_food_stock_return_and_round_receipt_save_retry_undo_public_record()
{
    let seed = (0..2000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&pilgrim())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
    let starting_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    place(&mut game, 0, "forest");
    place(&mut game, 0, "occupation");
    let play = Command::ChooseCard {
        player: 0,
        card: pilgrim(),
        cost: CostChoice::Resources,
    };
    until(&mut game, |g| g.legal_actions().contains(&play));
    apply(&mut game, play);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        starting_food + 2
    );
    let source = game.state.card_table.rule_source(0, pilgrim()).unwrap();
    let before = game.state.clone();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let command = Command::ReturnPersonalGood {
        player: 0,
        source,
        good: Good::Wood,
        amount: game.state.players[0].inventory[&Good::Wood],
    };
    let accepted = game
        .apply("normal-pilgrim-return", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-pilgrim-return", command.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    saved.apply("normal-pilgrim-return", command).unwrap();
    finish_queue(&mut game);
    finish_queue(&mut saved);
    assert_eq!(game, saved);
    game.validate().unwrap();
    assert!(game.record().replay().unwrap().game().state == game.state);
    let mut undo = game.clone();
    apply(&mut undo, Command::Undo { player: 0 });
    assert!(undo.state == before);
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == pilgrim()))
    });
    assert_eq!(game.state.round, 2);
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == pilgrim())
        .unwrap()
        .key;
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::Receive {
            goods: goods(&[(Good::Stone, 1)]),
        },
    };
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    game.apply("normal-pilgrim-joint", command.clone()).unwrap();
    saved.apply("normal-pilgrim-joint", command).unwrap();
    until(&mut game, |g| {
        g.state.phase == Phase::Work && g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut saved, |g| {
        g.state.phase == Phase::Work && g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(starting_food + 2))
    );
    assert!(game.state.lifecycle_trace.iter().any(|e|e.boundary.is_none() && matches!(&e.result,Some(rounds::LifecycleResult::AbilityReceipt {source:actual,goods:received,..}) if actual.source==source && received==&goods(&[(Good::Stone,1)]))));
    game.validate().unwrap();
    let record = game.record();
    assert!(
        !serde_json::to_string(&record)
            .unwrap()
            .contains("activation_event_id")
    );
    assert!(record.replay().unwrap().game().state == game.state);
}
#[test]
fn g_pilgrim_borrowed_stock_permission_uses_borrower_and_expires_before_payment_atomically() {
    let mut game = fixture();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![pilgrim()],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 1, pilgrim());
    let event_id = game.allocate_id().unwrap();
    let lease = occupation_sources::OccupationLease {
        source: occupation_sources::BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game
                .state
                .card_table
                .physical_rule_source(1, pilgrim())
                .unwrap(),
            event_id,
        },
        expiry: occupation_sources::LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 0,
        },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    game.state.lifecycle.clear();
    game.state.phase = Phase::Work;
    game.state.current_player = Some(0);
    game.state.players[0].inventory = goods(&[(Good::Wood, 2)]);
    game.state.players[1].inventory = goods(&[(Good::Wood, 3)]);
    let command = return_command(&game, Good::Wood, 2);
    apply(&mut game, command);
    finish_queue(&mut game);
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(game.state.players[1].inventory[&Good::Wood], 3);
    assert!(game.state.lifecycle_trace.iter().any(|e|matches!(&e.subject,Some(rounds::LifecycleSubject::PersonalStockReturn {source,..}) if *source==lease.rule_source())));
    game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
    let command = return_command(&game, Good::Wood, 1);
    apply(&mut game, command);
    until(&mut game, |g| {
        matches!(
            g.state.lifecycle.front().map(|s| &s.effect),
            Some(rounds::LifecycleEffect::ReturnPersonalGood { .. })
        )
    });
    assert_eq!(
        game.state.card_table.expire_occupation_lease(lease.expiry),
        Some(lease)
    );
    let before = game.clone();
    assert!(game.apply("expired-return-body", Command::Advance).is_err());
    assert_eq!(game, before);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 1);
}
#[test]
fn g_pilgrim_returns_stock_resources_but_not_food_or_housed_animals() {
    let mut game = fixture();
    game.state.lifecycle.clear();
    game.state.phase = Phase::Work;
    game.state.current_player = Some(0);
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 1),
        (Good::Clay, 1),
        (Good::Reed, 1),
        (Good::Stone, 1),
        (Good::Grain, 1),
        (Good::Vegetable, 1),
        (Good::Food, 1),
        (Good::Cattle, 1),
    ]);
    let operation = game.operation("goods-receive", None).unwrap();
    game.open_housing(0, operation, 0, None);
    let housing = game.housing_observation().unwrap();
    apply(
        &mut game,
        Command::ChooseHousing {
            player: 0,
            plan: housing.recommended,
        },
    );
    finish_queue(&mut game);
    let housed = game.state.players[0].housing.clone();
    assert!(!housed.is_empty());
    for good in [Good::Food, Good::Cattle] {
        let command = return_command(&game, good, 1);
        let before = game.clone();
        assert!(!game.legal_actions().contains(&command));
        assert!(game.apply("pilgrim-non-resource", command).is_err());
        assert_eq!(game, before);
    }
    for good in [
        Good::Wood,
        Good::Clay,
        Good::Reed,
        Good::Stone,
        Good::Grain,
        Good::Vegetable,
    ] {
        let command = return_command(&game, good, 1);
        assert!(game.legal_actions().contains(&command));
        apply(&mut game, command);
        finish_queue(&mut game);
    }
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 1), (Good::Cattle, 1)])
    );
    assert_eq!(game.state.players[0].housing, housed);
}
#[test]
fn g_pilgrim_return_before_round_start_and_pine_forest_follow_chosen_order() {
    let mut game = fixture();
    game.state.card_table = CardTable::new([
        vec![pilgrim(), CardId::PineForest],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, pilgrim());
    activate(&mut game, 0, CardId::PineForest);
    game.state.players[0].inventory = goods(&[(Good::Food, 1), (Good::Wood, 1)]);
    let source = game.stored_good_source(0, CardId::PineForest).unwrap();
    let command = return_command(&game, Good::Wood, 1);
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, |g| {
        !g.state.players[0].inventory.contains_key(&Good::Wood)
    });
    until_offer(&mut game);
    let timing = game.timing_observation().unwrap();
    let pine = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::PineForest)
        .unwrap()
        .key;
    let pilgrim_key = timing
        .choices
        .iter()
        .find(|c| c.source_card == pilgrim())
        .unwrap()
        .key;

    let mut pilgrim_first = game.clone();
    apply(
        &mut pilgrim_first,
        Command::ChooseEffectOption {
            player: 0,
            key: pilgrim_key,
            option: EffectOption::Receive {
                goods: goods(&[(Good::Wood, 1)]),
            },
        },
    );
    finish_queue(&mut pilgrim_first);
    assert_eq!(pilgrim_first.stored_good_remaining(source, Good::Wood), 0);
    assert_eq!(
        pilgrim_first.state.players[0].inventory,
        goods(&[(Good::Food, 1), (Good::Wood, 1)])
    );

    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: pine,
        },
    );
    until(&mut game, |g| {
        g.stored_good_remaining(source, Good::Wood) == 1
    });
    until_offer(&mut game);
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == pilgrim())
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::Receive {
                goods: goods(&[(Good::Wood, 1)]),
            },
        },
    );
    finish_queue(&mut game);
    assert_eq!(game.stored_good_remaining(source, Good::Wood), 1);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 1), (Good::Wood, 1)])
    );
}

#[test]
fn g_pilgrim_large_stock_has_private_bounded_choices_and_accepts_intermediate_amount() {
    let mut game = fixture();
    game.state.lifecycle.clear();
    game.state.phase = Phase::Work;
    game.state.current_player = Some(0);
    game.state.players[0].inventory = goods(&[(Good::Wood, 100), (Good::Food, 1)]);
    let actions = game.legal_actions();
    let first = return_command(&game, Good::Wood, 1);
    let last = return_command(&game, Good::Wood, 100);
    let middle = return_command(&game, Good::Wood, 42);
    assert!(actions.contains(&first));
    assert!(actions.contains(&last));
    assert!(!actions.contains(&middle));
    let domain = game.observe(0).unwrap().personal_return_domain.unwrap();
    assert!(domain.truncated);
    assert_eq!(domain.maximums.get(&Good::Wood), Some(&100));
    assert!(game.observe(1).unwrap().personal_return_domain.is_none());
    apply(&mut game, middle);
    finish_queue(&mut game);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Wood, 58), (Good::Food, 1)])
    );
}
#[test]
fn g_pilgrim_round_start_eligibility_uses_current_zero_stock_for_each_reward() {
    for (inventory, expected) in [
        (goods(&[(Good::Food, 2), (Good::Grain, 1)]), 4),
        (goods(&[(Good::Reed, 1)]), 1),
    ] {
        let mut game = fixture();
        game.state.players[0].inventory = inventory;
        until_offer(&mut game);
        let t = game.timing_observation().unwrap();
        let c = t
            .choices
            .iter()
            .find(|c| c.source_card == pilgrim())
            .unwrap();
        let TimingEffect::ChooseReceive { options } = &c.effect else {
            panic!()
        };
        assert_eq!(options.len(), expected);
        if expected == 1 {
            assert_eq!(options, &vec![goods(&[(Good::Food, 1)])]);
        } else {
            assert!(
                options
                    .iter()
                    .all(|option| !option.contains_key(&Good::Food))
            );
        }
    }
    let mut game = fixture();
    game.state.players[0].inventory = goods(&[(Good::Food, 1), (Good::Wood, 1)]);
    finish_queue(&mut game);
    assert!(game.state.lifecycle_trace.iter().all(|event|!matches!(&event.result,Some(rounds::LifecycleResult::AbilityReceipt {source,..}) if source.card()==pilgrim())));
}

#[test]
fn g_pilgrim_card_food_that_is_personal_supply_blocks_only_the_zero_food_reward() {
    let options = cards::zero_stock_reward_options(&Inventory::new(), 1);
    assert_eq!(options.len(), 4);
    assert!(
        options
            .iter()
            .all(|option| !option.contains_key(&Good::Food))
    );
    assert!(cards::zero_stock_reward_options(&goods(&[(Good::Wood, 1)]), 1).is_empty());
}
