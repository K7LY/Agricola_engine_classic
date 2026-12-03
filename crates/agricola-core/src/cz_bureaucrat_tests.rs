use super::*;
use crate::rounds::LifecycleEffect;
use crate::stored_goods::{StoredGoodAction, StoredGoodChange};

fn bureaucrat() -> CardId {
    CardId::Bureaucrat
}

#[test]
fn cz_bureaucrat_printed_definition_has_normal_fee_and_optional_food_deposit() {
    let definition = cards::card(bureaucrat()).unwrap();
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(bureaucrat()).min_players, Some(4));
    assert_eq!(
        cards::on_play(bureaucrat(), 1).unwrap(),
        vec![cards::Effect::ChooseStoreGood {
            source: bureaucrat(),
            maximum: 3
        }]
    );
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("bureaucrat-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("invalid-bureaucrat", command).is_err());
    assert!(*game == before, "rejection must preserve the complete game");
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.timing_frames.is_empty()
}
fn ready(game: &Game, player: usize) -> bool {
    settled(game) && game.state.phase == Phase::Work && game.state.current_player == Some(player)
}
fn stage(game: &Game, expected: Stage) -> bool {
    game.state.lifecycle.is_empty()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == expected)
}
fn worker(game: &Game, player: usize) -> usize {
    (0..game.state.players[player].workers.len())
        .find(|&index| {
            game.worker_availability(player, index)
                .unwrap()
                .is_available()
        })
        .unwrap()
}
fn progress(game: &mut Game) {
    if let Some(timing) = game.timing_observation() {
        let command = timing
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
            );
        apply(game, command);
        return;
    }
    if let Some(feeding) = game.feeding_observation() {
        apply(
            game,
            Command::Feed {
                player: feeding.player,
                food: 0,
            },
        );
        return;
    }
    if let Some(housing) = game.housing_observation() {
        apply(
            game,
            Command::ChooseHousing {
                player: housing.player,
                plan: housing.recommended,
            },
        );
        return;
    }
    if game.state.lifecycle.is_empty() {
        if let Some(pending) = &game.state.pending {
            if pending.stage == Stage::ActionChoice {
                let player = pending.player;
                let command = match pending.space.as_str() {
                    "starting_player" => Command::FinishAction { player },
                    "p5_build_room_or_traveling_players" => {
                        Command::ChooseTravelingPlayers { player }
                    }
                    "plow_field" => Command::ChooseFarm {
                        wood_substitution: None,
                        construction_payment: None,
                        player,
                        plan: farm::FarmPlan::Plow {
                            cells: vec![game.state.players[player].farm.legal_field_cells()[0]],
                            source: PlowSource::Ordinary,
                        },
                        room_costs: vec![],
                        renovation_cost: None,
                        wood_carver: None,
                        decline_hedge_keeper: false,
                    },
                    other => panic!("unexpected filler action: {other}"),
                };
                apply(game, command);
                return;
            }
        } else if game.state.phase == Phase::Work {
            let player = game.state.current_player.unwrap();
            let worker = worker(game, player);
            for space in [
                "day_laborer",
                "fishing",
                "reed_bank",
                "clay_pit",
                "p5_wood_4",
                "p5_clay_3",
                "forest",
                "grain_seeds",
                "p5_build_room_or_traveling_players",
                "plow_field",
            ] {
                if !game.space_occupants(space).is_empty() {
                    continue;
                }
                let id = format!("bureaucrat-filler-{}", game.ledger.len());
                if game
                    .apply(
                        &id,
                        Command::Place {
                            player,
                            worker,
                            space: space.into(),
                        },
                    )
                    .is_ok()
                {
                    return;
                }
            }
            panic!("no cheap filler action for player {player}");
        }
    }
    apply(game, Command::Advance);
}
#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_200 {
        if stop(game) {
            return;
        }
        progress(game);
    }
    panic!(
        "Bureaucrat boundary: round {}, phase {:?}, player {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.current_player,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}
fn place(game: &mut Game, player: usize, space: &str) {
    until(game, |game| ready(game, player));
    let worker = worker(game, player);
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
}
fn activate(game: &mut Game, player: usize, card: CardId) {
    let conditions = game.card_play_conditions(player, Some(0));
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &goods(&[
                (Good::Food, 20),
                (Good::Wood, 20),
                (Good::Reed, 20),
                (Good::Clay, 20),
                (Good::Stone, 20),
            ]),
            CostChoice::Resources,
            conditions,
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(
            ready,
            event,
            conditions.farm,
            cards::CardPlayTiming::Ordinary,
        )
        .unwrap();
    game.create_card_action_space(player, card, event).unwrap();
}
fn fixture(starting: usize, active: &[CardId], extra: &[CardId], foreign: &[CardId]) -> Game {
    let mut game = Game::new(42, starting).unwrap();
    game.state.card_table = CardTable::new([
        std::iter::once(bureaucrat())
            .chain(active.iter().copied())
            .chain(extra.iter().copied())
            .collect(),
        foreign.to_vec(),
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 8)]);
    game.state.players[1].inventory = goods(&[(Good::Food, 8), (Good::Wood, 1), (Good::Reed, 4)]);
    for &card in active {
        activate(&mut game, 0, card);
    }
    game
}
fn begin_bureaucrat(game: &mut Game, space: &str) {
    place(game, 0, space);
    until(game, |game| stage(game, Stage::ActionChoice));
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card: bureaucrat(),
            cost: CostChoice::Resources,
        },
    );
    until(game, |game| game.stored_good_deposit_choices().is_some());
}
fn stored(source: card_table::CardPlayHistory, action: StoredGoodAction) -> Command {
    Command::UseStoredGood {
        player: source.owner,
        source,
        action,
    }
}
fn deposit(game: &mut Game, amount: u32) -> card_table::CardPlayHistory {
    let source = game.stored_good_source(0, bureaucrat()).unwrap();
    apply(game, stored(source, StoredGoodAction::Deposit { amount }));
    until(game, settled);
    source
}
fn payment_body(game: &Game) -> bool {
    game.state.lifecycle.front().is_some_and(|step| {
        step.event.boundary.is_none()
            && matches!(
                step.effect,
                LifecycleEffect::ChangeStoredGood {
                    change: StoredGoodChange::PlacementPayment { .. },
                    ..
                }
            )
    })
}
fn payments(game: &Game) -> Vec<&LifecycleEvent> {
    game.state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(LifecycleResult::StoredGoodChange {
                        change: StoredGoodChange::PlacementPayment { .. },
                        ..
                    })
                )
        })
        .collect()
}
fn assert_paid_placement(game: &Game, source: card_table::CardPlayHistory, space: &str) {
    let event = payments(game).last().copied().unwrap();
    let cause = event.action_cause.unwrap();
    assert_eq!(cause.player, source.owner);
    assert_eq!(event.operation.target, "goods-pay");
    let worker_event_id = match event.result.as_ref().unwrap() {
        LifecycleResult::StoredGoodChange {
            source: actual,
            good: Good::Food,
            amount: 1,
            change: StoredGoodChange::PlacementPayment { worker_event_id },
        } => {
            assert_eq!(*actual, source);
            *worker_event_id
        }
        other => panic!("unexpected payment {other:?}"),
    };
    assert_eq!(event.operation.parent_event_id, Some(worker_event_id));
    assert!(game.state.trace.iter().any(|entry| {
        entry.actor == source.owner
            && entry.space == space
            && entry.stage == Stage::WorkerPlaceBody
            && entry
                .operation
                .as_ref()
                .is_some_and(|operation| operation.event_id == worker_event_id)
    }));
    assert!(
        game.state
            .trace
            .iter()
            .any(|entry| entry.actor == source.owner
                && entry.space == space
                && entry.stage == Stage::ActionUseEnd
                && entry.work_turn.event_id == cause.work_turn_event_id)
    );
}

#[test]
fn cz_bureaucrat_actual_deposit_bounds_personal_food_and_can_be_declined() {
    for amount in 0..=3 {
        let mut game = fixture(0, &[], &[], &[]);
        begin_bureaucrat(&mut game, "occupation");
        let source = game.stored_good_source(0, bureaucrat()).unwrap();
        let food = game.state.players[0].inventory[&Good::Food];
        reject(
            &mut game,
            stored(source, StoredGoodAction::Deposit { amount: 4 }),
        );
        let mut wrong = source;
        wrong.event_id += 1;
        reject(
            &mut game,
            stored(wrong, StoredGoodAction::Deposit { amount: 1 }),
        );
        let source = deposit(&mut game, amount);
        assert_eq!(game.stored_good_remaining(source, Good::Food), amount);
        assert_eq!(game.state.players[0].inventory[&Good::Food], food - amount);
        reject(
            &mut game,
            stored(source, StoredGoodAction::Deposit { amount: 1 }),
        );
        assert_eq!(
            game.card_stock_observations()
                .iter()
                .find(|stock| stock.card == bureaucrat())
                .unwrap()
                .goods,
            vec![Good::Food; amount as usize]
        );
    }
}

#[test]
fn fl_wooden_draisine_pays_bureaucrat_once_for_an_occupied_second_space() {
    let mut game = fixture(0, &[CardId::WoodenDraisine], &[], &[]);
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 2);
    game.state.current_player = Some(0);
    let other = WorkerRef::Family { index: 0 };
    *game.state.players[1].person_location_mut(other).unwrap() = Some("clay_pit".into());
    for (id, good) in [("forest", Good::Wood), ("clay_pit", Good::Clay)] {
        game.state
            .spaces
            .iter_mut()
            .find(|space| space.id == id)
            .unwrap()
            .accumulation = goods(&[(good, 4)]);
    }
    let mut both = game.clone();
    *both.state.players[2].person_location_mut(other).unwrap() = Some("forest".into());
    place(&mut both, 0, "forest");
    until(&mut both, |g| stage(g, Stage::WorkerPlaceBody));
    assert!(!both.legal_actions().iter().any(|cmd|matches!(cmd,
       Command::ChooseEffectOption{option:EffectOption::DraisineRoute{route},..} if route.second=="clay_pit")));
    place(&mut game, 0, "forest");
    until(&mut game, |g| {
        g.legal_actions().iter().any(|cmd|matches!(cmd,
        Command::ChooseEffectOption{option:EffectOption::DraisineRoute{route},..} if route.second=="clay_pit"))
    });
    let ride=game.legal_actions().into_iter().find(|cmd|matches!(cmd,
        Command::ChooseEffectOption{option:EffectOption::DraisineRoute{route},..} if route.second=="clay_pit")).unwrap();
    apply(&mut game, ride);
    until(&mut game, settled);
    assert_eq!(game.stored_good_remaining(source, Good::Food), 1);
    assert_eq!(game.space_occupants("clay_pit").len(), 2);
    assert_eq!(payments(&game).len(), 1);
    assert_eq!(game.state.players[0].inventory[&Good::Clay], 2);
}
#[test]
fn cz_bureaucrat_exact_one_own_or_other_person_and_actual_payment_per_round() {
    for own in [false, true] {
        let mut game = fixture(0, &[], &[CardId::Cook], &[]);
        begin_bureaucrat(&mut game, "occupation");
        let source = deposit(&mut game, 3);
        let space = if own {
            "occupation"
        } else {
            "p5_reed_stone_wood"
        };
        if !own {
            place(&mut game, 1, space);
            until(&mut game, settled);
        }
        until(&mut game, |game| ready(game, 0));
        assert_eq!(game.space_occupants(space).len(), 1);
        place(&mut game, 0, space);
        if own {
            until(&mut game, |game| stage(game, Stage::ActionChoice));
            apply(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card: CardId::Cook,
                    cost: CostChoice::Resources,
                },
            );
        }
        until(&mut game, settled);
        assert_eq!(game.space_occupants(space).len(), 2);
        assert_eq!(game.stored_good_remaining(source, Good::Food), 2);
        assert!(game.bureaucrat_placement_source(0, space).is_none());
        assert_paid_placement(&game, source, space);
    }
}

#[test]
fn cz_bureaucrat_empty_accumulation_bonus_does_not_replace_printed_fixed_goods() {
    let mut game = fixture(0, &[CardId::Woodcutter], &[], &[]);
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 3);
    place(&mut game, 1, "forest");
    until(&mut game, settled);
    until(&mut game, |game| ready(game, 0));
    assert!(
        game.state
            .spaces
            .iter()
            .find(|space| space.id == "forest")
            .unwrap()
            .accumulation
            .is_empty()
    );
    let worker = worker(&game, 0);
    reject(
        &mut game,
        Command::Place {
            player: 0,
            worker,
            space: "forest".into(),
        },
    );
    assert_eq!(game.stored_good_remaining(source, Good::Food), 3);
    assert!(payments(&game).is_empty());
}

#[test]
fn cz_bureaucrat_actual_parent_and_newborn_are_two_occupants() {
    let mut game = fixture(0, &[], &[], &[]);
    set_current_round_space_for_test(&mut game, "family_growth_without_room");
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 3);
    place(&mut game, 1, "family_growth_without_room");
    until(&mut game, |game| stage(game, Stage::FamilyGrowthChoice));
    apply(
        &mut game,
        Command::ChooseFamilyGrowthDestination {
            player: 1,
            destination: FamilyGrowthDestination::Supply,
        },
    );
    until(&mut game, settled);
    until(&mut game, |game| ready(game, 0));
    assert_eq!(game.space_occupants("family_growth_without_room").len(), 2);
    assert!(game.state.players[1].newborns.contains(&2));
    let worker = worker(&game, 0);
    reject(
        &mut game,
        Command::Place {
            player: 0,
            worker,
            space: "family_growth_without_room".into(),
        },
    );
    assert_eq!(game.stored_good_remaining(source, Good::Food), 3);
}

#[test]
fn cz_bureaucrat_adopted_person_rule_includes_an_actually_placed_guest() {
    let mut game = fixture(0, &[], &[], &[CardId::Guest]);
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 3);
    place(&mut game, 1, "starting_player");
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Guest,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, settled);
    until(&mut game, |game| game.state.round == 2 && ready(game, 1));
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 1,
            guest: 0,
            space: "grain_seeds".into(),
        },
    );
    until(&mut game, settled);
    place(&mut game, 0, "grain_seeds");
    until(&mut game, settled);
    assert_eq!(game.space_occupants("grain_seeds").len(), 2);
    assert_eq!(
        game.state.players[1].guest_workers[0].space.as_deref(),
        Some("grain_seeds")
    );
    assert_eq!(game.stored_good_remaining(source, Good::Food), 2);
    assert_paid_placement(&game, source, "grain_seeds");
}

#[test]
fn cz_bureaucrat_free_field_warden_permission_does_not_spend_stored_food() {
    let mut game = fixture(0, &[CardId::FieldWarden], &[], &[]);
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 3);
    place(&mut game, 1, "plow_field");
    until(&mut game, settled);
    place(&mut game, 0, "plow_field");
    until(&mut game, |game| stage(game, Stage::WorkerPlaceBody));
    assert!(
        matches!(game.state.pending.as_ref().unwrap().placement_permission,
        Some(stored_goods::PlacementPermission::SourceAccess(source)) if source.card() == CardId::FieldWarden)
    );
    until(&mut game, settled);
    assert_eq!(game.stored_good_remaining(source, Good::Food), 3);
    assert!(payments(&game).is_empty());
    assert_eq!(game.space_occupants("plow_field").len(), 2);
}

#[test]
fn cz_bureaucrat_live_payment_body_rejects_source_loss_and_partial_save_retries() {
    let mut game = fixture(0, &[], &[], &[]);
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 1);
    place(&mut game, 1, "p5_reed_stone_wood");
    until(&mut game, settled);
    until(&mut game, |game| ready(game, 0));
    let initial = game.state.clone();
    place(&mut game, 0, "p5_reed_stone_wood");
    until(&mut game, payment_body);
    let mut lost = game.clone();
    lost.state.card_table = CardTable::default();
    reject(&mut lost, Command::Advance);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let paid = game.apply("last-food-payment", Command::Advance).unwrap();
    assert_eq!(
        restored
            .apply("last-food-payment", Command::Advance)
            .unwrap(),
        paid
    );
    let once = game.clone();
    assert_eq!(
        game.apply("last-food-payment", Command::Advance).unwrap(),
        paid
    );
    assert!(game == once);
    until(&mut game, |game| stage(game, Stage::WorkerPlaceBody));
    until(&mut restored, |game| stage(game, Stage::WorkerPlaceBody));
    assert_eq!(game.stored_good_remaining(source, Good::Food), 0);
    let mut lost = game.clone();
    lost.state.card_table = CardTable::default();
    reject(&mut lost, Command::Advance);
    let mut wrong = game.clone();
    wrong.state.pending.as_mut().unwrap().worker_event_id += 1;
    reject(&mut wrong, Command::Advance);
    let placed = game.apply("bound-worker-body", Command::Advance).unwrap();
    assert_eq!(
        restored
            .apply("bound-worker-body", Command::Advance)
            .unwrap(),
        placed
    );
    let once = game.clone();
    assert_eq!(
        game.apply("bound-worker-body", Command::Advance).unwrap(),
        placed
    );
    assert!(game == once);
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(game == restored);
    assert_paid_placement(&game, source, "p5_reed_stone_wood");
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == initial,
        "Undo must restore the complete placement state"
    );
    assert_eq!(game.stored_good_remaining(source, Good::Food), 1);
}

#[test]
fn cz_bureaucrat_out_of_turn_withdrawal_is_actual_card_receipt_and_restores_decision() {
    let mut game = fixture(0, &[], &[], &[CardId::Cook]);
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 3);
    place(&mut game, 1, "p5_occupation_or_family_growth");
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    let pending = game.state.pending.clone();
    let trace = game.state.trace.clone();
    let food = game.state.players[0].inventory[&Good::Food];
    let before_withdrawal = game.state.clone();
    let command = stored(source, StoredGoodAction::Withdraw { amount: 2 });
    assert!(game.legal_actions_for(0).unwrap().contains(&command));
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(step.effect, LifecycleEffect::WithdrawStoredGood { .. })
        })
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let received = game.apply("withdraw-body", Command::Advance).unwrap();
    assert_eq!(
        restored.apply("withdraw-body", Command::Advance).unwrap(),
        received
    );
    let once = game.clone();
    assert_eq!(
        game.apply("withdraw-body", Command::Advance).unwrap(),
        received
    );
    assert!(game == once);
    until(&mut game, |game| game.state.lifecycle.is_empty());
    until(&mut restored, |game| game.state.lifecycle.is_empty());
    assert!(game == restored);
    assert_eq!(game.state.pending, pending);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.trace, trace);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    assert_eq!(game.stored_good_remaining(source, Good::Food), 1);
    let received: Vec<_> = game.state.lifecycle_trace.iter().filter(|event|
        event.boundary.is_none() && matches!(&event.result,
            Some(LifecycleResult::ImmediateCardReceipt { card, activation_event_id,
                from: GoodsSource::CardStock { card: from, activation_event_id: stock }, goods, .. })
                if *card == bureaucrat() && *from == bureaucrat() && *activation_event_id == source.event_id
                    && *stock == source.event_id && goods == &super::goods(&[(Good::Food, 2)]))).collect();
    assert_eq!(received.len(), 1);
    let after = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.operation.event_id == received[0].operation.event_id
                && event.boundary == Some(Boundary::After)
        })
        .unwrap();
    let context = rule_actions::TimingContext::from_lifecycle(after).unwrap();
    assert_eq!(
        serde_json::to_value(context).unwrap()["goods_receipt"]["cause"],
        serde_json::to_value(cards::GoodsReceiptCause::Card { card: bureaucrat() }).unwrap()
    );
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert!(
        undone.state == before_withdrawal,
        "human Undo must restore the exact interrupted foreign choice"
    );
    assert_eq!(undone.stored_good_remaining(source, Good::Food), 3);
    let choose = Command::ChooseCard {
        player: 1,
        card: CardId::Cook,
        cost: CostChoice::Resources,
    };
    apply(&mut game, choose);
    until(&mut game, settled);
}

#[test]
fn cz_bureaucrat_withdraw_during_foreign_feeding_preserves_that_exact_offer() {
    let mut game = fixture(0, &[], &[], &[]);
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 3);
    until(&mut game, |game| {
        game.state.round == 4
            && game
                .feeding_observation()
                .is_some_and(|feed| feed.player == 1)
    });
    let feeding = game.feeding_observation();
    let pending = game.state.pending.clone();
    apply(
        &mut game,
        stored(source, StoredGoodAction::Withdraw { amount: 1 }),
    );
    until(&mut game, |game| game.feeding_observation() == feeding);
    assert_eq!(game.state.pending, pending);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.stored_good_remaining(source, Good::Food), 2);
}

#[test]
fn cz_bureaucrat_real_lasso_second_placement_and_withdrawal_keep_the_pair() {
    let mut game = fixture(1, &[CardId::Lasso], &[], &[]);
    set_current_round_space_for_test(&mut game, "sheep");
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 3);
    until(&mut game, |game| game.state.round == 2 && ready(game, 1));
    place(&mut game, 1, "p5_reed_stone_wood");
    until(&mut game, settled);
    place(&mut game, 0, "sheep");
    until(&mut game, |game| stage(game, Stage::Handoff));
    let pending = game.state.pending.clone();
    apply(
        &mut game,
        stored(source, StoredGoodAction::Withdraw { amount: 1 }),
    );
    until(&mut game, |game| game.state.lifecycle.is_empty());
    assert_eq!(game.state.pending, pending);
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "p5_reed_stone_wood".into(),
    };
    assert!(game.person_pair_placement_actions().contains(&second));
    apply(&mut game, second);
    until(&mut game, settled);
    assert_eq!(game.state.current_player, Some(1));
    assert_paid_placement(&game, source, "p5_reed_stone_wood");
    assert_eq!(game.stored_good_remaining(source, Good::Food), 1);
}

fn snitch_flipped() -> (Game, card_table::CardPlayHistory) {
    let mut game = fixture(0, &[], &[CardId::Snitch], &[]);
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 3);
    place(&mut game, 0, "p5_occupation_or_family_growth");
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Snitch,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Snitch)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Snitch)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: timing.player,
            key,
            option: EffectOption::DeactivateOccupation {
                card: bureaucrat(),
                goods: goods(&[(Good::Food, 5)]),
            },
        },
    );
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&bureaucrat())
    );
    assert!(
        !game
            .state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&bureaucrat())
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    assert_eq!(game.stored_good_remaining(source, Good::Food), 3);
    (game, source)
}

#[test]
fn cz_bureaucrat_actual_snitch_flip_preserves_visible_physical_stock() {
    let (game, source) = snitch_flipped();
    assert_eq!(
        game.card_stock_observations()
            .iter()
            .find(|stock| stock.card == bureaucrat())
            .unwrap()
            .goods,
        vec![Good::Food; 3]
    );
    assert_eq!(game.stored_good_remaining(source, Good::Food), 3);
}

#[test]
fn cz_bureaucrat_actual_snitch_flip_disables_new_placement_and_withdrawal() {
    let (mut game, source) = snitch_flipped();
    let stock = game.state.players[0].inventory.clone();
    reject(
        &mut game,
        stored(source, StoredGoodAction::Withdraw { amount: 1 }),
    );
    assert_eq!(game.state.players[0].inventory, stock);
    until(&mut game, |game| game.state.round == 2 && ready(game, 0));
    place(&mut game, 0, "reed_bank");
    until(&mut game, settled);
    place(&mut game, 1, "p5_reed_stone_wood");
    until(&mut game, settled);
    until(&mut game, |game| ready(game, 0));
    let worker = worker(&game, 0);
    reject(
        &mut game,
        Command::Place {
            player: 0,
            worker,
            space: "p5_reed_stone_wood".into(),
        },
    );
    assert_eq!(game.stored_good_remaining(source, Good::Food), 3);
}

#[test]
fn cz_bureaucrat_first_actual_starting_player_remains_the_rounds_owner() {
    let mut game = fixture(0, &[], &[], &[]);
    begin_bureaucrat(&mut game, "occupation");
    deposit(&mut game, 1);
    place(&mut game, 1, "starting_player");
    until(&mut game, settled);
    assert_eq!(game.state.starting_player, 1);
    place(&mut game, 0, "starting_player");
    until(&mut game, settled);
    assert_eq!(game.state.starting_player, 1);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.space == "starting_player" && entry.stage == Stage::ActionUseBody)
            .count(),
        2
    );
}

#[test]
fn cz_bureaucrat_normal_e_cz_deal_saved_deposit_undo_and_public_record() {
    let seed = (0..2_048)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::E, Deck::Cz], None)
                .unwrap()
                .hands[0]
                .contains(&bureaucrat())
        })
        .expect("bounded normal E/Cz Bureaucrat hand");
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
    place(&mut game, 0, "day_laborer");
    until(&mut game, settled);
    begin_bureaucrat(&mut game, "p5_occupation_or_family_growth");
    let source = game.stored_good_source(0, bureaucrat()).unwrap();
    let command = stored(source, StoredGoodAction::Deposit { amount: 3 });
    let accepted = game
        .apply("normal-deposit-choice", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-deposit-choice", command).unwrap(),
        accepted
    );
    assert!(game == once);
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    LifecycleEffect::ChangeStoredGood {
                        change: StoredGoodChange::Deposit,
                        ..
                    }
                )
        })
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let paid = game.apply("normal-deposit-body", Command::Advance).unwrap();
    assert_eq!(
        restored
            .apply("normal-deposit-body", Command::Advance)
            .unwrap(),
        paid
    );
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(game == restored);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    until(&mut game, |game| game.state.round == 2 && ready(game, 0));
    place(&mut game, 0, "reed_bank");
    until(&mut game, settled);
    place(&mut game, 1, "p5_reed_stone_wood");
    until(&mut game, settled);
    until(&mut game, |game| ready(game, 0));
    apply(
        &mut game,
        stored(source, StoredGoodAction::Withdraw { amount: 2 }),
    );
    until(&mut game, |game| game.state.lifecycle.is_empty());
    let initial = game.state.clone();
    place(&mut game, 0, "p5_reed_stone_wood");
    until(&mut game, payment_body);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = game
        .apply("normal-placement-pay", Command::Advance)
        .unwrap();
    assert_eq!(
        restored
            .apply("normal-placement-pay", Command::Advance)
            .unwrap(),
        accepted
    );
    let once = game.clone();
    assert_eq!(
        game.apply("normal-placement-pay", Command::Advance)
            .unwrap(),
        accepted
    );
    assert!(game == once);
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(game == restored);
    assert_eq!(game.stored_good_remaining(source, Good::Food), 0);
    assert_paid_placement(&game, source, "p5_reed_stone_wood");
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "public replay state must match exactly"
    );
    assert!(
        replay.record() == record,
        "public replay record must match exactly"
    );
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        assert!(
            replay.observe(viewer).unwrap() == live,
            "viewer {viewer}: replay differs beyond Undo controls"
        );
    }
    for entry in &record.commands {
        let value = serde_json::to_value(&entry.command).unwrap();
        if value["type"] == "use_stored_good" {
            assert_eq!(
                value["source_card"],
                serde_json::to_value(bureaucrat()).unwrap()
            );
            assert_eq!(value["player"], 0);
            assert!(!serde_json::to_string(&value).unwrap().contains("event_id"));
            assert!(value.get("round").is_none());
            assert!(value["progress"]["round"].is_number());
        }
    }
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == initial,
        "Undo must restore the complete normal placement state"
    );
    game.validate().unwrap();
}

fn withdraw_at_real_delayed_guest_offer(guest_owner: usize) {
    let mut game = if guest_owner == 0 {
        fixture(0, &[], &[CardId::Keg], &[])
    } else {
        fixture(0, &[], &[], &[CardId::Keg])
    };
    begin_bureaucrat(&mut game, "occupation");
    let source = deposit(&mut game, 3);
    place(&mut game, guest_owner, "forest");
    until(&mut game, settled);
    if guest_owner == 0 {
        until(&mut game, |game| game.state.round == 2 && ready(game, 0));
    }
    place(&mut game, guest_owner, "starting_player");
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    apply(
        &mut game,
        Command::ChooseCard {
            player: guest_owner,
            card: CardId::Keg,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| game.delayed_guest_offer().is_some());
    let offer = game.delayed_guest_offer().unwrap();
    assert_eq!(offer.0, guest_owner);
    assert_eq!(game.stored_good_remaining(source, Good::Food), 3);
    let choices = game.legal_actions();
    let offered_step = game.state.lifecycle.front().cloned();
    let pending = game.state.pending.clone();
    let actor = game.state.current_player;
    let guests = game.state.players[guest_owner].guest_workers.clone();
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let withdrawal = stored(source, StoredGoodAction::Withdraw { amount: 1 });
    assert!(
        game.legal_actions_for(0).unwrap().contains(&withdrawal),
        "the owner is advertised an anytime withdrawal during the real guest offer"
    );
    apply(&mut game, withdrawal);
    until(&mut game, |game| game.delayed_guest_offer() == Some(offer));
    assert_eq!(game.state.lifecycle.front().cloned(), offered_step);
    assert_eq!(game.state.pending, pending);
    assert_eq!(game.state.current_player, actor);
    assert_eq!(game.legal_actions(), choices);
    assert_eq!(game.state.players[guest_owner].guest_workers, guests);
    assert_eq!(game.stored_good_remaining(source, Good::Food), 2);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food + 1
    );
    let receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary.is_none()
                && matches!(&event.result, Some(LifecycleResult::ImmediateCardReceipt {
            card, activation_event_id, from: GoodsSource::CardStock { .. }, goods, ..
        }) if *card == bureaucrat() && *activation_event_id == source.event_id
            && goods == &super::goods(&[(Good::Food, 1)]))
        })
        .unwrap();
    let boundaries: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| event.operation.event_id == receipt.operation.event_id)
        .map(|event| event.boundary)
        .collect();
    assert_eq!(
        boundaries,
        vec![Some(Boundary::Before), None, Some(Boundary::After)]
    );
    let use_guest = guest_owner == 0;
    apply(
        &mut game,
        Command::ChooseDelayedGuest {
            player: offer.0,
            guest: offer.1,
            use_guest,
        },
    );
    assert_eq!(
        game.state.players[guest_owner].guest_workers[offer.1].use_decision,
        if use_guest {
            worker_availability::GuestUseDecision::Accepted
        } else {
            worker_availability::GuestUseDecision::Declined
        }
    );
    if use_guest {
        until(&mut game, |game| ready(game, guest_owner));
        apply(
            &mut game,
            Command::PlaceGuest {
                player: guest_owner,
                guest: offer.1,
                space: "p5_reed_stone_wood".into(),
            },
        );
        until(&mut game, settled);
        assert_eq!(
            game.state.players[guest_owner].guest_workers[offer.1]
                .space
                .as_deref(),
            Some("p5_reed_stone_wood")
        );
    }
}

#[test]
fn cz_bureaucrat_withdraw_during_own_real_delayed_guest_offer_restores_and_accepts() {
    withdraw_at_real_delayed_guest_offer(0);
}

#[test]
fn cz_bureaucrat_withdraw_during_foreign_real_delayed_guest_offer_restores_and_declines() {
    withdraw_at_real_delayed_guest_offer(1);
}

#[test]
fn cz_bureaucrat_normal_withdraw_during_automatic_replenishment_replays_exact_progress() {
    let seed = (0..2_048)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::E, Deck::Cz], None)
                .unwrap()
                .hands[0]
                .contains(&bureaucrat())
        })
        .expect("bounded normal E/Cz Bureaucrat hand");
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
    place(&mut game, 0, "day_laborer");
    until(&mut game, settled);
    begin_bureaucrat(&mut game, "p5_occupation_or_family_growth");
    let source = deposit(&mut game, 3);
    until(&mut game, |game| {
        game.state.round == 2
            && game.state.phase == Phase::Replenish
            && game.state.current_player.is_none()
    });
    assert!(
        game.automatic_advance_available(),
        "the withdrawal must interrupt a boundary public replay would otherwise advance"
    );
    assert_eq!(
        game.state.lifecycle.front().unwrap().event.boundary,
        Some(Boundary::Start)
    );
    let pending = game.state.pending.clone();
    let lifecycle = game.state.lifecycle.clone();
    let actor = game.state.current_player;
    let trace = game.state.trace.clone();
    let withdrawal = stored(source, StoredGoodAction::Withdraw { amount: 1 });
    assert!(game.legal_actions_for(0).unwrap().contains(&withdrawal));
    apply(&mut game, withdrawal);
    until(&mut game, |game| {
        game.state.lifecycle == lifecycle && game.state.pending == pending
    });
    assert_eq!(game.state.current_player, actor);
    assert_eq!(game.state.trace, trace);
    assert_eq!(game.state.phase, Phase::Replenish);
    assert!(game.state.current_player.is_none());
    assert_eq!(game.stored_good_remaining(source, Good::Food), 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    until(&mut game, |game| game.state.round == 2 && ready(game, 0));
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "withdrawal during automatic replenishment must replay at that exact boundary"
    );
    assert!(
        replay.record() == record,
        "public record must match exactly"
    );
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        assert!(
            replay.observe(viewer).unwrap() == live,
            "viewer {viewer}: exact progress differs beyond Undo controls"
        );
    }
    let wire = serde_json::to_value(&record).unwrap();
    let index = wire["commands"]
        .as_array()
        .unwrap()
        .iter()
        .position(|entry| {
            entry["command"]["type"] == "use_stored_good"
                && entry["command"]["action"]["type"] == "withdraw"
        })
        .unwrap();
    assert_eq!(wire["commands"][index]["command"]["progress"]["round"], 2);
    let mut missing = wire.clone();
    missing["commands"][index]["command"]
        .as_object_mut()
        .unwrap()
        .remove("progress");
    assert!(serde_json::from_value::<GameRecord>(missing).is_err());
    let mut runtime_id = wire.clone();
    runtime_id["commands"][index]["command"]["progress"]["event_id"] = 1.into();
    assert!(serde_json::from_value::<GameRecord>(runtime_id).is_err());
    let mut unreachable = wire;
    unreachable["commands"][index]["command"]["progress"]["round"] = 0.into();
    assert!(
        serde_json::from_value::<GameRecord>(unreachable)
            .unwrap()
            .replay()
            .is_err()
    );
}

#[test]
fn cz_bureaucrat_unpaid_accepted_placement_reserves_exactly_one_stored_food() {
    for amount in [1, 3] {
        let mut game = fixture(0, &[], &[], &[]);
        begin_bureaucrat(&mut game, "occupation");
        let source = deposit(&mut game, amount);
        place(&mut game, 1, "p5_reed_stone_wood");
        until(&mut game, settled);
        place(&mut game, 0, "p5_reed_stone_wood");
        assert!(stage(&game, Stage::WorkerPlaceBefore));
        assert!(
            matches!(game.state.pending.as_ref().unwrap().placement_permission,
            Some(stored_goods::PlacementPermission::StoredFood {
                source: actual, payment_event_id: None,
            }) if actual == source)
        );
        let withdraw_all = stored(source, StoredGoodAction::Withdraw { amount });
        assert!(
            !game.legal_actions_for(0).unwrap().contains(&withdraw_all),
            "the accepted placement already reserves its one Food before payment is queued"
        );
        reject(&mut game, withdraw_all);
        if amount == 3 {
            let pending = game.state.pending.clone();
            let lifecycle = game.state.lifecycle.clone();
            for amount in [1, 2] {
                assert!(
                    game.legal_actions_for(0)
                        .unwrap()
                        .contains(&stored(source, StoredGoodAction::Withdraw { amount }))
                );
            }
            apply(
                &mut game,
                stored(source, StoredGoodAction::Withdraw { amount: 2 }),
            );
            until(&mut game, |game| {
                game.state.lifecycle == lifecycle && game.state.pending == pending
            });
        }
        assert_eq!(game.stored_good_remaining(source, Good::Food), 1);
        until(&mut game, payment_body);
        apply(&mut game, Command::Advance);
        until(&mut game, settled);
        assert_eq!(game.stored_good_remaining(source, Good::Food), 0);
        assert_eq!(game.space_occupants("p5_reed_stone_wood").len(), 2);
        assert_paid_placement(&game, source, "p5_reed_stone_wood");
    }
}
