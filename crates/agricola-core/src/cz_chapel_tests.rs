use super::*;
use crate::rounds::LifecycleEffect;

#[test]
fn cz_chapel_printed_contract_creates_a_shared_action() {
    let definition = cards::card(CardId::Chapel).expect("Chapel executes");
    assert_eq!(definition.kind, cards::CardKind::MinorImprovement);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 1);
    assert_eq!(cards::metadata(CardId::Chapel).min_players, None);
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Clay, 2)]),
        }
    );
    assert!(
        definition
            .modifiers
            .iter()
            .any(|modifier| matches!(modifier,
        cards::Modifier::AdditionalActionSpace { rule }
            if rule.id == "chapel" && rule.other_player_food_fee == 0))
    );
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("chapel-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("invalid-chapel", command).is_err());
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

fn stage(game: &Game, stage: Stage) -> bool {
    game.state.lifecycle.is_empty()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == stage)
}

fn available_worker(game: &Game, player: usize) -> usize {
    (0..game.state.players[player].workers.len())
        .find(|&worker| {
            game.worker_availability(player, worker)
                .unwrap()
                .is_available()
        })
        .expect("ordinary turn has an available family member")
}

fn progress(game: &mut Game) {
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
                    other => panic!("unexpected filler action choice: {other}"),
                };
                apply(game, command);
                return;
            }
        } else if game.state.phase == Phase::Work {
            let player = game.state.current_player.expect("ordinary work player");
            let worker = available_worker(game, player);
            // Keep occupations, Chapel, and the stone source for explicit test decisions.
            for space in [
                "day_laborer",
                "fishing",
                "reed_bank",
                "clay_pit",
                "p5_wood_4",
                "grain_seeds",
                "p5_clay_3",
                "forest",
                "p5_build_room_or_traveling_players",
                "plow_field",
            ] {
                let id = format!("chapel-filler-{}", game.ledger.len());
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
            panic!("no bounded filler placement for player {player}");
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
        "Chapel boundary: round {}, phase {:?}, player {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.current_player,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}

fn place(game: &mut Game, player: usize, space: &str) {
    until(game, |game| ready(game, player));
    let worker = available_worker(game, player);
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
}

fn play(game: &mut Game, player: usize, space: &str, card: CardId, cost: CostChoice) {
    place(game, player, space);
    until(game, |game| stage(game, Stage::ActionChoice));
    apply(game, Command::ChooseCard { player, card, cost });
    until(game, settled);
}

fn activate(game: &mut Game, player: usize, card: CardId) -> u64 {
    let conditions = game.card_play_conditions(player, Some(0));
    let cost = match cards::card(card).unwrap().cost {
        cards::CardCost::ResourceAlternatives { options } => CostChoice::ResourceAlternative {
            goods: options[0].clone(),
        },
        _ => CostChoice::Resources,
    };
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &goods(&[
                (Good::Food, 20),
                (Good::Clay, 20),
                (Good::Wood, 20),
                (Good::Reed, 20),
                (Good::Stone, 20),
            ]),
            cost,
            conditions,
            game.state.round,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(
            ready,
            activation,
            conditions.farm,
            cards::CardPlayTiming::Ordinary,
        )
        .unwrap();
    game.create_card_action_space(player, card, activation)
        .unwrap();
    activation
}

fn fixture(visitor: usize, extra: &[CardId]) -> Game {
    let mut game = Game::new(81, visitor).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        if player == 0 {
            std::iter::once(CardId::Chapel)
                .chain(extra.iter().copied())
                .collect()
        } else {
            vec![]
        }
    }))
    .unwrap();
    activate(&mut game, 0, CardId::Chapel);
    game.state.players[visitor].inventory = goods(&[(Good::Stone, 3)]);
    game.state.players[visitor].begging = 3;
    game
}

fn visit(game: &mut Game, player: usize) {
    place(game, player, "chapel");
    until(game, |game| stage(game, Stage::ActionChoice));
}

fn exchange(player: usize, amount: u8) -> Command {
    Command::ChooseCardActionSpace {
        player,
        choice: CardActionSpaceChoice::ReturnBegging { amount },
    }
}

fn payment_body(game: &Game) -> bool {
    game.state.lifecycle.front().is_some_and(|step| {
        step.event.boundary.is_none()
            && matches!(step.effect, LifecycleEffect::ChapelExchange { .. })
    })
}

fn storage_events(game: &Game) -> Vec<&LifecycleEvent> {
    game.state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::ChapelExchange { .. }))
        })
        .collect()
}

fn assert_visit(game: &Game, visitor: usize, amount: u8, cause: ActionUseCause) {
    let events = storage_events(game);
    let event = events.last().expect("actual successful Chapel payment");
    assert_eq!(event.actor, Some(visitor));
    assert_eq!(event.action_cause, Some(cause));
    assert_eq!(event.operation.target, "goods-pay");
    assert_eq!(event.operation.parent_event_id, Some(cause.action_event_id));
    assert!(
        matches!(event.result, Some(LifecycleResult::ChapelExchange {
        source, player, stones,
    }) if source.card == CardId::Chapel && source.owner == 0
        && player == visitor && stones == amount)
    );
    let boundaries: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|other| other.operation.event_id == event.operation.event_id)
        .map(|other| other.boundary)
        .collect();
    assert_eq!(
        boundaries,
        vec![Some(Boundary::Before), None, Some(Boundary::After)]
    );
    assert!(game.state.trace.iter().any(|entry| entry.actor == visitor
        && entry.stage == Stage::ActionUseEnd
        && entry.space == "chapel"
        && entry.action_use.as_ref().is_some_and(|action| {
            action
                .card_space_visit
                .is_some_and(|visit| visit.source.card == CardId::Chapel)
        })));
    assert!(!game.state.lifecycle_trace.iter().any(|entry| matches!(
        &entry.result,
        Some(LifecycleResult::ImmediateCardReceipt {
            card: CardId::Chapel,
            ..
        })
    )));
}

#[test]
fn cz_chapel_visitors_return_begging_into_owner_storage_once_with_save_and_undo() {
    for visitor in [0, 1] {
        for amount in [1, 2] {
            let mut game = fixture(visitor, &[]);
            let initial = game.state.clone();
            let owner_stock = game.state.players[0].inventory.clone();
            visit(&mut game, visitor);
            let cause = game.state.pending.as_ref().unwrap().action_cause().unwrap();
            let command = exchange(visitor, amount);
            let accepted = game.apply("chapel-selection", command.clone()).unwrap();
            let once = game.clone();
            assert_eq!(game.apply("chapel-selection", command).unwrap(), accepted);
            assert!(game == once);
            until(&mut game, payment_body);
            assert_eq!(game.state.players[visitor].begging, 3);
            assert_eq!(game.state.players[visitor].inventory[&Good::Stone], 3);
            let mut restored: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            let paid = game.apply("chapel-payment-body", Command::Advance).unwrap();
            assert_eq!(
                restored
                    .apply("chapel-payment-body", Command::Advance)
                    .unwrap(),
                paid
            );
            let once = game.clone();
            assert_eq!(
                game.apply("chapel-payment-body", Command::Advance).unwrap(),
                paid
            );
            assert!(game == once);
            until(&mut game, settled);
            until(&mut restored, settled);
            assert!(game == restored);
            assert_eq!(game.state.players[visitor].begging, 3 - u32::from(amount));
            assert_eq!(
                game.state.players[visitor].inventory[&Good::Stone],
                3 - u32::from(amount)
            );
            if visitor != 0 {
                assert_eq!(game.state.players[0].inventory, owner_stock);
            }
            let storage = game.stored_card_goods_observations();
            assert_eq!(storage.len(), 1);
            assert_eq!(storage[0].source.owner, 0);
            assert_eq!(storage[0].goods, goods(&[(Good::Stone, u32::from(amount))]));
            assert_eq!(
                game.calculate_outcome().scores[0].cards,
                1 + i64::from(amount)
            );
            assert_eq!(game.stored_card_resource_points(1), 0);
            assert_visit(&game, visitor, amount, cause);
            apply(&mut game, Command::Undo { player: visitor });
            assert_eq!(game.state, initial);
            assert!(game.stored_card_goods_observations().is_empty());
        }
    }
}

#[test]
fn cz_chapel_zero_exchange_is_legal_and_invalid_or_expired_payments_are_atomic() {
    for visitor in [0, 1] {
        let mut game = fixture(visitor, &[]);
        game.state.players[visitor].inventory.clear();
        game.state.players[visitor].begging = 0;
        visit(&mut game, visitor);
        assert_eq!(
            game.chapel_choices(visitor, "chapel"),
            vec![exchange(visitor, 0)]
        );
        reject(&mut game, exchange(visitor, 1));
        reject(&mut game, exchange(visitor, 3));
        reject(&mut game, exchange((visitor + 1) % PLAYER_COUNT, 0));
        let cause = game.state.pending.as_ref().unwrap().action_cause().unwrap();
        apply(&mut game, exchange(visitor, 0));
        until(&mut game, settled);
        assert!(game.stored_card_goods_observations().is_empty());
        assert_visit(&game, visitor, 0, cause);
    }
    let mut base = fixture(1, &[]);
    visit(&mut base, 1);
    apply(&mut base, exchange(1, 2));
    until(&mut base, payment_body);
    for fault in 0..5 {
        let mut invalid = base.clone();
        match fault {
            0 => invalid.state.card_table = CardTable::default(),
            1 => invalid.state.players[1].inventory.clear(),
            2 => invalid.state.players[1].begging = 1,
            3 => invalid.state.pending.as_mut().unwrap().action_event_id += 1,
            4 => {
                let action = invalid
                    .state
                    .spaces
                    .iter_mut()
                    .find(|space| space.id == "chapel")
                    .unwrap();
                if let action_spaces::ActionSpaceSource::Card { source } = &mut action.source {
                    source.activation_event_id += 1;
                }
            }
            _ => unreachable!(),
        }
        reject(&mut invalid, Command::Advance);
    }
    assert!(
        serde_json::from_value::<CardActionSpaceChoice>(
            serde_json::json!({"return_begging":{"amount":1,"extra":true}})
        )
        .is_err()
    );
}

fn replay_matches(game: &Game) {
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        assert!(
            replay.observe(viewer).unwrap() == live,
            "viewer {viewer}: replay differs beyond Undo controls"
        );
    }
}

fn normal_chapel(required: &[CardId]) -> Game {
    let seed = (0..20_000)
        .find(|&seed| {
            let deal = setup::deal_cards_from_pool(seed, &[Deck::E, Deck::Cz], None).unwrap();
            required.iter().all(|card| deal.hands[0].contains(card))
        })
        .expect("bounded normal E/Cz hand");
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
    place(&mut game, 0, "p5_clay_3");
    until(&mut game, settled);
    place(&mut game, 0, "starting_player");
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Chapel,
        cost: CostChoice::Resources,
    };
    let accepted = game.apply("normal-chapel-play", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("normal-chapel-play", command).unwrap(), accepted);
    assert!(game == once);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory[&Good::Clay], 1);
    assert!(game.chapel_source("chapel").is_some());
    game
}

fn collect_stone(game: &mut Game, player: usize, round: u8) {
    until(game, |game| {
        game.state.round == round && ready(game, player)
    });
    place(game, player, "p5_reed_stone_wood");
    until(game, settled);
}

#[test]
fn cz_chapel_normal_e_cz_play_preserves_actual_payment_save_retry_undo_and_public_record() {
    for visitor in [0, 1] {
        let mut game = normal_chapel(&[CardId::Chapel]);
        collect_stone(&mut game, visitor, 2);
        collect_stone(&mut game, visitor, 3);
        until(&mut game, |game| {
            game.state.round == 5 && ready(game, visitor)
        });
        assert_eq!(game.state.players[visitor].begging, 4);
        assert_eq!(game.state.players[visitor].inventory[&Good::Stone], 2);
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .any(|event| event.round == 4
                    && event.actor == Some(visitor)
                    && matches!(
                        event.result,
                        Some(LifecycleResult::Feeding {
                            paid: 0,
                            begging: 4,
                            ..
                        })
                    ))
        );
        let initial = game.state.clone();
        visit(&mut game, visitor);
        let cause = game.state.pending.as_ref().unwrap().action_cause().unwrap();
        apply(&mut game, exchange(visitor, 2));
        until(&mut game, payment_body);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        restored.validate().unwrap();
        let accepted = game.apply("normal-chapel-body", Command::Advance).unwrap();
        assert_eq!(
            restored
                .apply("normal-chapel-body", Command::Advance)
                .unwrap(),
            accepted
        );
        let once = game.clone();
        assert_eq!(
            game.apply("normal-chapel-body", Command::Advance).unwrap(),
            accepted
        );
        assert!(game == once);
        until(&mut game, settled);
        until(&mut restored, settled);
        assert!(game == restored);
        assert_eq!(game.state.players[visitor].begging, 2);
        assert!(
            !game.state.players[visitor]
                .inventory
                .contains_key(&Good::Stone)
        );
        assert_visit(&game, visitor, 2, cause);
        game.validate().unwrap();
        replay_matches(&game);
        apply(&mut game, Command::Undo { player: visitor });
        assert_eq!(game.state, initial);
        game.validate().unwrap();
    }
}

#[test]
fn cz_chapel_real_lasso_second_person_may_pay_and_undo_both_placements() {
    let mut game = fixture(0, &[CardId::Lasso]);
    activate(&mut game, 0, CardId::Lasso);
    set_current_round_space_for_test(&mut game, "sheep");
    let initial = game.state.clone();
    place(&mut game, 0, "sheep");
    until(&mut game, |game| stage(game, Stage::Handoff));
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "chapel".into(),
    };
    assert!(game.person_pair_placement_actions().contains(&second));
    apply(&mut game, second);
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    assert!(matches!(
        game.state.pending.as_ref().unwrap().completion,
        PendingCompletion::PersonPairSecond { .. }
    ));
    assert!(game.chapel_choices(0, "chapel").contains(&exchange(0, 2)));
    let cause = game.state.pending.as_ref().unwrap().action_cause().unwrap();
    apply(&mut game, exchange(0, 2));
    until(&mut game, settled);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.players[0].begging, 1);
    assert_eq!(storage_events(&game).len(), 1);
    assert_visit(&game, 0, 2, cause);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.actor == 0 && entry.stage == Stage::WorkerPlaceBody)
            .count(),
        2
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, initial);
}

#[test]
fn cz_chapel_card_space_is_not_a_waltzer_board_neighbor() {
    let mut game = fixture(0, &[CardId::Waltzer]);
    let activation = activate(&mut game, 0, CardId::Waltzer);
    game.queue_green_action_layout(CardId::Waltzer, activation, 0)
        .unwrap();
    until(&mut game, |game| game.state.lifecycle.is_empty());
    place(&mut game, 0, "grain_seeds");
    until(&mut game, |game| stage(game, Stage::Handoff));
    assert!(
        !game
            .person_pair_placement_actions()
            .iter()
            .any(|command| matches!(command, Command::Place { space, .. } if space == "chapel"))
    );
    reject(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "chapel".into(),
        },
    );
}

#[test]
fn cz_chapel_storage_is_not_personal_stone_for_scoring_or_improvement_payment() {
    let mut game = fixture(1, &[CardId::StoneCarversHall, CardId::SausageGrinder]);
    activate(&mut game, 0, CardId::StoneCarversHall);
    visit(&mut game, 1);
    apply(&mut game, exchange(1, 2));
    until(&mut game, settled);
    assert_eq!(game.calculate_outcome().scores[0].cards, 5);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Stone));
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::SausageGrinder)
            .is_empty()
    );
    assert_eq!(game.stored_card_resource_points(0), 2);
    assert_eq!(storage_events(&game).len(), 1);
}

#[test]
fn cz_chapel_counts_as_a_played_improvement_for_carp_pond_and_village_elder() {
    let mut game = fixture(
        0,
        &[CardId::SpitRoast, CardId::CarpPond, CardId::VillageElder],
    );
    game.state.players[0].inventory.insert(Good::Wood, 1);
    activate(&mut game, 0, CardId::VillageElder);
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::CarpPond)
            .is_empty()
    );
    play(
        &mut game,
        0,
        "starting_player",
        CardId::SpitRoast,
        CostChoice::Resources,
    );
    assert!(
        !game
            .card_choices_for_card_at(0, "starting_player", CardId::CarpPond)
            .is_empty()
    );
    let with_elder = game.calculate_outcome().scores[0].cards;
    let mut without_elder = game.clone();
    let activation = without_elder
        .state
        .card_table
        .activation(CardId::VillageElder)
        .unwrap()
        .event_id;
    let cause = without_elder.allocate_id().unwrap();
    without_elder
        .state
        .card_table
        .deactivate_occupation(0, CardId::VillageElder, activation, cause)
        .unwrap();
    assert_eq!(
        with_elder - without_elder.calculate_outcome().scores[0].cards,
        3
    );
}

#[test]
fn cz_chapel_normal_madonna_return_ends_active_storage_without_refunding_stone() {
    let mut game = normal_chapel(&[CardId::Chapel, CardId::FishingRod, CardId::MadonnaStatue]);
    until(&mut game, |game| game.state.round == 2 && ready(game, 0));
    place(&mut game, 0, "forest");
    until(&mut game, settled);
    play(
        &mut game,
        0,
        "starting_player",
        CardId::FishingRod,
        CostChoice::Resources,
    );
    collect_stone(&mut game, 0, 3);
    collect_stone(&mut game, 0, 4);
    until(&mut game, |game| game.state.round == 5 && ready(game, 0));
    assert_eq!(game.state.players[0].begging, 4);
    visit(&mut game, 0);
    apply(&mut game, exchange(0, 2));
    until(&mut game, settled);
    assert_eq!(game.stored_card_resource_points(0), 2);
    until(&mut game, |game| ready(game, 0));
    let initial = game.state.clone();
    let stock = game.state.players[0].inventory.clone();
    play(
        &mut game,
        0,
        "starting_player",
        CardId::MadonnaStatue,
        CostChoice::ReturnImprovements {
            cards: vec![CardId::Chapel, CardId::FishingRod],
        },
    );
    assert!(game.chapel_source("chapel").is_none());
    assert!(game.stored_card_goods_observations().is_empty());
    assert_eq!(game.stored_card_resource_points(0), 0);
    assert_eq!(game.state.players[0].inventory, stock);
    assert_eq!(storage_events(&game).len(), 1);
    game.validate().unwrap();
    replay_matches(&game);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, initial);
    assert_eq!(game.stored_card_resource_points(0), 2);
    game.validate().unwrap();
}
