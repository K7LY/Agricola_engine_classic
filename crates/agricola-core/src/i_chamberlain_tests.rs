use super::*;

#[test]
fn i_chamberlain_printed_definition_is_executable() {
    let id = CardId::try_from(101238).unwrap();
    let definition = cards::card(id).expect("classic I Chamberlain must execute");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(1));
}

use crate::action_spaces::CardActionSpaceRef;
use crate::card_table::CardTable;
use crate::farm::FarmPlan;
use crate::future_rounds::StageFiveOrder;
use crate::rounds::{LifecycleEffect, LifecycleStep};

fn apply(game: &mut Game, command: Command) {
    let id = format!("chamberlain-{}", game.ledger.len());
    game.apply(&id, command).unwrap();
}

fn activate(game: &mut Game, owner: usize) -> CardActionSpaceRef {
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        if player == owner {
            vec![CardId::Chamberlain]
        } else {
            vec![]
        }
    }))
    .unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            owner,
            CardId::Chamberlain,
            &game.state.players[owner].inventory,
            cards::CostChoice::Resources,
            Some(0),
            game.state.round,
        )
        .unwrap();
    let event_id = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, event_id)
        .unwrap();
    CardActionSpaceRef {
        card: CardId::Chamberlain,
        owner,
        activation_event_id: event_id,
    }
}

fn fixture(round: u8, owner: usize) -> (Game, CardActionSpaceRef) {
    let mut game = Game::new(17, 0).unwrap();
    game.state.lifecycle.clear();
    game.state.pending = None;
    game.state.phase = Phase::Work;
    game.state.round = round;
    game.state.current_player = Some(owner);
    game.state.spaces = fixed_spaces();
    for id in game.round_order.iter().take(usize::from(round)) {
        game.state.spaces.push(round_space(id));
    }
    let source = activate(&mut game, owner);
    (game, source)
}

fn request(game: &mut Game, source: CardActionSpaceRef) {
    let parent = game.allocate_id().unwrap();
    game.request_future_rounds(source, parent, None).unwrap();
}

fn drain(game: &mut Game) {
    for _ in 0..100 {
        if game.state.lifecycle.is_empty() && game.state.pending.is_none() {
            return;
        }
        let actions = game.legal_actions();
        let command = actions
            .iter()
            .find(|a| matches!(a, Command::ChooseEffect { .. }))
            .or_else(|| {
                actions.iter().find(|a| {
                    matches!(
                        a,
                        Command::FinishTiming { .. } | Command::FinishAction { .. }
                    )
                })
            })
            .or_else(|| actions.iter().find(|a| matches!(a, Command::Advance)))
            .cloned()
            .unwrap_or_else(|| panic!("unexpected choice: {actions:?}"));
        apply(game, command);
    }
    panic!("Chamberlain operation did not finish");
}

#[test]
fn i_chamberlain_orders_actual_stage_five_spaces_and_limits_early_access() {
    let (mut game, source) = fixture(11, 2);
    request(&mut game, source);
    assert_eq!(
        game.observe(0)
            .unwrap()
            .future_round_order
            .as_ref()
            .unwrap()
            .player,
        2
    );
    assert_eq!(game.legal_actions().len(), 2);
    apply(
        &mut game,
        Command::ChooseFutureRoundOrder {
            player: 2,
            order: StageFiveOrder::GrowthThenPlow,
        },
    );
    drain(&mut game);
    assert_eq!(
        &game.round_order[11..],
        &[
            "family_growth_without_room",
            "plow_and_sow",
            "renovate_then_fences"
        ]
    );
    let growth = game
        .state
        .spaces
        .iter()
        .find(|s| s.id == "family_growth_without_room")
        .expect("real growth space");
    assert!(growth.implementation.usable());
    assert_eq!(
        game.placement_permission(2, crate::WorkerRef::Family { index: 0 }, &growth.id)
            .unwrap(),
        Some(crate::stored_goods::PlacementPermission::SourceAccess(
            source.physical_rule_source()
        ))
    );
    assert!(
        game.placement_permission(1, crate::WorkerRef::Family { index: 0 }, &growth.id)
            .is_err()
    );
    let observed = game
        .observe(0)
        .unwrap()
        .spaces
        .into_iter()
        .find(|s| s.id == growth.id)
        .unwrap();
    assert_eq!(observed.early_access.unwrap().opening_round, 12);
    let command = Command::Place {
        player: 2,
        worker: 0,
        space: growth.id.clone(),
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drain(&mut game);
    assert_eq!(game.state.players[2].workers.len(), 3);
    assert!(game.state.players[2].newborns.contains(&2));
    assert!(
        game.placement_permission(
            2,
            crate::WorkerRef::Family { index: 0 },
            "family_growth_without_room"
        )
        .is_err()
    );
}

#[test]
fn i_chamberlain_order_save_retry_undo_and_information_barrier() {
    let (mut game, source) = fixture(11, 0);
    request(&mut game, source);
    let before = game.state.clone();
    let command = Command::ChooseFutureRoundOrder {
        player: 0,
        order: StageFiveOrder::PlowThenGrowth,
    };
    let receipt = game.apply("chamberlain-order", command.clone()).unwrap();
    assert!(matches!(
        game.record().commands.last().unwrap().command,
        RecordDecision::ChooseFutureRoundOrder {
            player: 0,
            order: StageFiveOrder::PlowThenGrowth
        }
    ));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(
        restored.apply("chamberlain-order", command).unwrap(),
        receipt
    );
    assert_eq!(restored, game);
    let mut undone = restored.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state, before);
    assert!(undone.future_round_order_observation().is_some());
    apply(&mut game, Command::Advance);
    apply(&mut restored, Command::Advance);
    assert!(game.observe(0).unwrap().undo_barrier_warning.is_some());
    apply(&mut game, Command::Advance);
    apply(&mut restored, Command::Advance);
    assert_eq!(restored, game);
    assert!(game.undo.is_none());
    let once = game.clone();
    assert!(
        game.apply(
            "chamberlain-no-undo-after-reveal",
            Command::Undo { player: 0 }
        )
        .is_err()
    );
    assert_eq!(game, once);
    drain(&mut game);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .filter(|s| s.id == "plow_and_sow")
            .count(),
        1
    );
}

#[test]
fn i_chamberlain_late_reveal_preserves_past_order_and_guards_frozen_body() {
    let (mut game, source) = fixture(12, 1);
    let old_order = game.round_order.clone();
    request(&mut game, source);
    assert!(game.future_round_order_observation().is_none());
    apply(&mut game, Command::Advance);
    let before = game.clone();
    game.state.card_table = CardTable::default();
    let changed = game.clone();
    assert!(
        game.apply("chamberlain-source-removed", Command::Advance)
            .is_err()
    );
    assert_eq!(game, changed);
    game = before;
    if let LifecycleEffect::RevealFutureRounds { reveal } =
        &mut game.state.lifecycle.front_mut().unwrap().effect
    {
        reveal.schedule[0].round = 12;
    } else {
        panic!("expected frozen body")
    }
    let changed = game.clone();
    assert!(
        game.apply("chamberlain-altered-schedule", Command::Advance)
            .is_err()
    );
    assert_eq!(game, changed);
    let (mut valid, source) = fixture(12, 1);
    request(&mut valid, source);
    drain(&mut valid);
    assert_eq!(valid.round_order, old_order);
    assert_eq!(valid.state.spaces.len(), fixed_spaces().len() + 14);
    let (last, source) = fixture(14, 0);
    assert!(last.quote_future_rounds(source, None).is_none());
}

fn queue_body(game: &mut Game, effect: LifecycleEffect) {
    let operation = game.operation("test-round-phase", None).unwrap();
    game.state.lifecycle.push_back(LifecycleStep::new(
        Phase::RoundStart,
        game.state.round,
        &operation,
        None,
        None,
        effect,
    ));
    game.refresh_lifecycle_state();
}

#[test]
fn i_chamberlain_regular_opening_reuses_board_and_starts_refill_on_schedule() {
    let (mut game, source) = fixture(11, 0);
    request(&mut game, source);
    apply(
        &mut game,
        Command::ChooseFutureRoundOrder {
            player: 0,
            order: StageFiveOrder::PlowThenGrowth,
        },
    );
    drain(&mut game);
    let space = game
        .state
        .spaces
        .iter_mut()
        .find(|s| s.id == "plow_and_sow")
        .unwrap();
    space.accumulation.insert(Good::Food, 2);
    space.refill.insert(Good::Food, 1);
    queue_body(&mut game, LifecycleEffect::Replenish);
    apply(&mut game, Command::Advance);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == "plow_and_sow")
            .unwrap()
            .accumulation[&Good::Food],
        2
    );
    game.state.round = 12;
    queue_body(&mut game, LifecycleEffect::RevealRound);
    assert!(game.observe(0).unwrap().undo_barrier_warning.is_none());
    apply(&mut game, Command::Advance);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .filter(|s| s.id == "plow_and_sow")
            .count(),
        1
    );
    assert_eq!(
        game.placement_permission(1, crate::WorkerRef::Family { index: 0 }, "plow_and_sow")
            .unwrap(),
        None
    );
    queue_body(&mut game, LifecycleEffect::Replenish);
    apply(&mut game, Command::Advance);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == "plow_and_sow")
            .unwrap()
            .accumulation[&Good::Food],
        3
    );
}

#[test]
fn i_chamberlain_round_eleven_end_opens_mandatory_order_decision() {
    let (mut game, _) = fixture(10, 2);
    assert!(game.early_round_source().is_none());
    for player in &mut game.state.players {
        for worker in &mut player.workers {
            *worker = Some("forest".into());
        }
    }
    game.state.current_player = None;
    game.state.phase = Phase::WorkPhaseComplete;
    for _ in 0..80 {
        if game.future_round_order_observation().is_some() {
            break;
        }
        let actions = game.legal_actions();
        let command = actions
            .iter()
            .find(|a| matches!(a, Command::ChooseEffect { player: 2, .. }))
            .or_else(|| actions.iter().find(|a| matches!(a, Command::Advance)))
            .cloned()
            .unwrap_or_else(|| panic!("round11 must open the mandatory effect: {actions:?}"));
        apply(&mut game, command);
    }
    assert_eq!(game.state.round, 11);
    assert_eq!(game.future_round_order_observation().unwrap().player, 2);
    assert!(
        game.state
            .spaces
            .iter()
            .any(|s| s.id == game.round_order[10])
    );
    assert!(
        !game
            .state
            .spaces
            .iter()
            .any(|s| s.id == "renovate_then_fences")
    );
}

fn automatic(game: &mut Game) {
    for _ in 0..100 {
        if !game.legal_actions().contains(&Command::Advance) {
            return;
        }
        apply(game, Command::Advance);
    }
    panic!("automatic stage did not stop");
}

#[test]
fn i_chamberlain_normal_i_deal_card_play_save_retry_undo_and_public_record() {
    let seed = (0..256)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Chamberlain)
        })
        .expect("normal I deal includes Chamberlain");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    automatic(&mut game);
    let before = game.state.clone();
    let record_before = game.record();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    automatic(&mut game);
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Chamberlain,
        cost: cards::CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&command));
    let receipt = game
        .apply("chamberlain-normal-play", command.clone())
        .unwrap();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(
        saved.apply("chamberlain-normal-play", command).unwrap(),
        receipt
    );
    assert_eq!(saved, game);
    drain(&mut game);
    drain(&mut saved);
    assert_eq!(saved, game);
    game.validate().unwrap();
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Chamberlain)
    );
    assert!(game.early_round_source().is_none());
    assert_eq!(game.state.spaces.len(), before.spaces.len());
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, before);
    assert_eq!(saved.record(), record_before);
    saved.validate().unwrap();
}

#[test]
fn i_chamberlain_late_card_body_reveals_without_an_order_prompt() {
    let (mut game, _) = fixture(12, 1);
    game.state.card_table =
        CardTable::new([vec![], vec![CardId::Chamberlain], vec![], vec![], vec![]]).unwrap();
    game.state.players[1].inventory.insert(Good::Food, 20);
    let order = game.round_order.clone();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "occupation".into(),
        },
    );
    automatic(&mut game);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Chamberlain,
            cost: cards::CostChoice::Resources,
        },
    );
    drain(&mut game);
    assert_eq!(game.round_order, order);
    assert_eq!(game.state.spaces.len(), fixed_spaces().len() + 14);
    assert!(game.future_round_order_observation().is_none());
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|e| matches!(e.result, Some(LifecycleResult::FutureRoundCards { .. })))
    );
}

#[test]
fn i_chamberlain_interaction_fixture_scholar_pre_reveal_preserves_paid_taster() {
    // Ownership and the late-round house are fixtures; all nested decisions use commands.
    let mut game = Game::new(17, 0).unwrap();
    game.state.lifecycle.clear();
    game.state.pending = None;
    game.state.round = 10;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    game.state.spaces = fixed_spaces();
    for id in game.round_order.iter().take(10) {
        game.state.spaces.push(round_space(id));
    }
    game.state.starting_player = 4;
    game.state.card_table = CardTable::new([
        vec![CardId::Taster],
        vec![CardId::Scholar, CardId::Chamberlain],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [(0, CardId::Taster), (1, CardId::Scholar)] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &game.state.players[owner].inventory,
                cards::CostChoice::Resources,
                Some(0),
                10,
            )
            .unwrap();
        let event_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, event_id)
            .unwrap();
    }
    for _ in 0..2 {
        game.state.players[1].farm = game.state.players[1]
            .farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
    }
    for player in &mut game.state.players {
        player.inventory.insert(Good::Food, 10);
        for worker in &mut player.workers {
            *worker = Some("forest".into());
        }
    }
    for _ in 0..200 {
        if game.future_round_order_observation().is_some() {
            break;
        }
        assert!(game.state.round <= 11);
        let actions = game.legal_actions();
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|choice| matches!(choice.source_card, CardId::Taster | CardId::Scholar))
                .map(|choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|command| matches!(command, Command::FinishTiming { .. }))
                        .cloned()
                })
        } else {
            None
        }
        .or_else(|| {
            actions
                .iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::ChooseCard {
                            player: 1,
                            card: CardId::Chamberlain,
                            ..
                        }
                    )
                })
                .cloned()
        })
        .or_else(|| {
            actions
                .iter()
                .find(|command| matches!(command, Command::Advance))
                .cloned()
        })
        .unwrap_or_else(|| panic!("Scholar reaches the round11 reveal: {actions:?}"));
        apply(&mut game, command);
    }
    assert_eq!(game.future_round_order_observation().unwrap().player, 1);
    assert_eq!(game.early_work_turn_player(), Some(0));
    assert_eq!(game.state.players[0].inventory[&Good::Food], 9);
    assert_eq!(game.state.players[4].inventory[&Good::Food], 11);
    assert_eq!(
        game.state
            .card_table
            .activation(CardId::Chamberlain)
            .unwrap()
            .round,
        11
    );
    assert!(
        !game
            .state
            .spaces
            .iter()
            .any(|space| space.id == game.round_order[10])
    );
    let choice = Command::ChooseFutureRoundOrder {
        player: 1,
        order: StageFiveOrder::PlowThenGrowth,
    };
    assert!(game.legal_actions().contains(&choice));
    apply(&mut game, choice);
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    for target in [&mut game, &mut saved] {
        for _ in 0..200 {
            if target.state.phase == Phase::Work
                && target.state.pending.is_none()
                && target.state.lifecycle.is_empty()
            {
                break;
            }
            let actions = target.legal_actions();
            assert!(
                !actions
                    .iter()
                    .any(|command| matches!(command, Command::ChooseFutureRoundOrder { .. })),
                "round-start End must not reveal again"
            );
            let command = actions
                .iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::FinishAction { .. } | Command::FinishTiming { .. }
                    )
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|command| matches!(command, Command::Advance))
                })
                .cloned()
                .unwrap_or_else(|| panic!("Scholar restores its parent: {actions:?}"));
            apply(target, command);
        }
        assert_eq!(target.state.current_player, Some(0));
        assert_eq!(target.early_work_turn_player(), Some(0));
        assert!(target.state.timing_frames.is_empty());
        assert!(target.state.pending.is_none());
        for space in &target.round_order {
            assert_eq!(
                target
                    .state
                    .spaces
                    .iter()
                    .filter(|candidate| &candidate.id == space)
                    .count(),
                1
            );
        }
        assert_eq!(
            target
                .state
                .lifecycle_trace
                .iter()
                .filter(|event| event.round == 11
                    && event.boundary.is_none()
                    && matches!(event.result, Some(LifecycleResult::FutureRoundCards { .. })))
                .count(),
            1
        );
        assert_eq!(
            target
                .state
                .lifecycle_trace
                .iter()
                .filter(|event| event.round == 11
                    && event.boundary.is_none()
                    && matches!(event.result, Some(LifecycleResult::Reveal { .. })))
                .count(),
            1
        );
    }
    assert_eq!(saved, game);
}
