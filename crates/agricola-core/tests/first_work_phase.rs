use agricola_core::{
    Boundary, Command, CommandSource, Game, GameRecord, Good, GoodsSource, ImplementationStatus,
    Phase, RecordDecision, RecordedDecision, RuleError, Stage,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn place(player: usize, worker: usize, space: &str) -> Command {
    Command::Place {
        player,
        worker,
        space: space.into(),
    }
}
fn resolve(game: &mut Game, prefix: &str) {
    let mut step = 0;
    while game.observe(0).unwrap().pending.is_some() {
        let command = if game
            .observe(0)
            .unwrap()
            .pending
            .as_ref()
            .is_some_and(|pending| {
                pending.space == "p5_build_room_or_traveling_players"
                    && pending.next_stage == Stage::ActionChoice
            }) {
            Command::ChooseTravelingPlayers {
                player: game.observe(0).unwrap().pending.unwrap().player,
            }
        } else if let Some(action) = game
            .legal_actions()
            .into_iter()
            .find(|a| matches!(a, Command::FinishAction { .. }))
        {
            action
        } else {
            Command::Advance
        };
        game.apply(&format!("{prefix}-{step}"), command).unwrap();
        step += 1;
        assert!(step < 30, "resolution must terminate");
    }
}

fn advance_automatic(game: &mut Game, prefix: &str) {
    for step in 0..10_000 {
        if game.legal_actions() != vec![Command::Advance] {
            return;
        }
        game.apply_bot(&format!("{prefix}-{step}"), Command::Advance)
            .unwrap();
    }
    panic!("automatic progress did not reach a decision");
}
fn amount(game: &Game, player: usize, good: Good) -> u32 {
    game.observe(player).unwrap().players[player]
        .inventory
        .get(&good)
        .copied()
        .unwrap_or(0)
}
fn accumulated(game: &Game, space: &str, good: Good) -> u32 {
    game.observe(0)
        .unwrap()
        .spaces
        .iter()
        .find(|s| s.id == space)
        .unwrap()
        .accumulation
        .get(&good)
        .copied()
        .unwrap_or(0)
}

#[test]
fn setup_has_real_five_player_actions_and_initial_food() {
    let game = Game::new(27, 3).unwrap();
    let view = game.observe(3).unwrap();
    assert_eq!(view.players.len(), 5);
    assert_eq!(view.spaces.len(), 17);
    assert_eq!(view.current_player, Some(3));
    assert_eq!(view.round_starting_player, 3);
    assert_eq!(amount(&game, 3, Good::Food), 2);
    assert_eq!(amount(&game, 0, Good::Food), 3);
    assert_eq!(accumulated(&game, "forest", Good::Wood), 3);
    assert_eq!(accumulated(&game, "p5_wood_4", Good::Wood), 4);
    assert!(view.spaces.iter().any(|s| s.id == "p5_take_animals"
        && matches!(s.implementation, ImplementationStatus::Supported)));
    assert!(view.spaces.iter().any(
        |s| s.id == "plow_field" && matches!(s.implementation, ImplementationStatus::Supported)
    ));
    assert!(view.spaces.iter().any(|s| s.id == "build_rooms_or_stables"
        && matches!(s.implementation, ImplementationStatus::Supported)));
    game.validate().unwrap();
}

#[test]
fn forest_take_then_receive_has_distinct_facts_and_holding() {
    let mut game = Game::new(0, 0).unwrap();
    game.apply("place", place(0, 0, "forest")).unwrap();
    let stages = [
        Stage::WorkerPlaceBefore,
        Stage::WorkerPlaceBody,
        Stage::WorkerPlaceAfter,
        Stage::ActionUseBefore,
        Stage::GoodsTakeBefore,
        Stage::GoodsTakeBody,
        Stage::GoodsReceiveBefore,
        Stage::GoodsReceiveBody,
        Stage::GoodsTakeDuring,
        Stage::GoodsReceiptReactions,
        Stage::GoodsReceiveAfter,
        Stage::GoodsTakeAfter,
        Stage::GoodsTakeSettlement,
        Stage::ActionUseAfter,
        Stage::ActionUseEnd,
        Stage::Handoff,
    ];
    let mut take_id = None;
    let mut receive_id = None;
    let action_id = game.observe(0).unwrap().pending.unwrap().action_event_id;
    for (step, stage) in stages.into_iter().enumerate() {
        assert_eq!(game.legal_actions(), vec![Command::Advance]);
        assert_eq!(game.observe(0).unwrap().pending.unwrap().next_stage, stage);
        let result = game
            .apply(&format!("advance-{step}"), Command::Advance)
            .unwrap();
        assert_eq!(result.events.len(), 1);
        let event = &result.events[0];
        assert_eq!(event.stage, stage);
        assert_eq!(event.boundary, stage.boundary());
        assert_eq!(event.work_turn.target, "work-turn");
        if let Some(operation) = &event.operation
            && (operation.target == "worker-place" || operation.target == "action-use")
        {
            assert_eq!(operation.parent_event_id, Some(event.work_turn.event_id));
        }
        if stage == Stage::WorkerPlaceBefore {
            assert_eq!(game.observe(0).unwrap().players[0].workers[0], None);
        }
        if stage == Stage::WorkerPlaceBody {
            assert_eq!(
                game.observe(0).unwrap().players[0].workers[0],
                Some("forest".into())
            );
        }
        if stage == Stage::GoodsTakeBody {
            assert_eq!(accumulated(&game, "forest", Good::Wood), 0);
            assert_eq!(amount(&game, 0, Good::Wood), 0);
            assert_eq!(
                game.observe(0).unwrap().pending.unwrap().holding[&Good::Wood],
                3
            );
            let operation = event.operation.as_ref().unwrap();
            take_id = Some(operation.event_id);
            assert_eq!(operation.parent_event_id, Some(action_id));
            assert_eq!(event.goods[0].cause.event_id, action_id);
            assert_eq!(
                event.goods[0].from,
                GoodsSource::ActionSpace {
                    space: "forest".into()
                }
            );
        }
        if stage == Stage::GoodsReceiveBody {
            assert_eq!(amount(&game, 0, Good::Wood), 3);
            assert!(game.observe(0).unwrap().pending.unwrap().holding.is_empty());
            assert_eq!(Some(event.goods[0].take_event_id), take_id);
            receive_id = Some(event.operation.as_ref().unwrap().event_id);
        }
        if stage == Stage::GoodsReceiveAfter {
            assert_eq!(event.boundary, Some(Boundary::After));
        }
    }
    assert_ne!(take_id, receive_id);
    assert_eq!(game.observe(0).unwrap().current_player, Some(1));
    assert_eq!(game.observe(0).unwrap().trace.len(), stages.len());
    game.validate().unwrap();
}

#[test]
fn mixed_source_action_preserves_source_and_cause_without_double_receipt() {
    let mut game = Game::new(91, 0).unwrap();
    game.apply("place", place(0, 0, "p5_reed_stone_wood"))
        .unwrap();
    resolve(&mut game, "advance");
    let view = game.observe(0).unwrap();
    let takes: Vec<_> = view
        .trace
        .iter()
        .filter(|e| e.stage == Stage::GoodsTakeBody)
        .collect();
    let receives: Vec<_> = view
        .trace
        .iter()
        .filter(|e| e.stage == Stage::GoodsReceiveBody)
        .collect();
    assert_eq!(takes.len(), 1);
    assert_eq!(takes[0].goods.len(), 2);
    assert_eq!(receives.len(), 2);
    assert_ne!(
        receives[0].goods[0].bundle_id,
        receives[1].goods[0].bundle_id
    );
    assert_eq!(
        receives[0].goods[0].take_event_id,
        receives[1].goods[0].take_event_id
    );
    assert_eq!(receives[0].goods[0].cause, receives[1].goods[0].cause);
    assert_eq!(
        receives[0].goods[0].from,
        GoodsSource::ActionSpace {
            space: "p5_reed_stone_wood".into()
        }
    );
    assert_eq!(receives[1].goods[0].from, GoodsSource::GeneralStock);
    for good in [Good::Reed, Good::Stone, Good::Wood] {
        assert_eq!(amount(&game, 0, good), 1);
    }
    game.validate().unwrap();
}

#[test]
fn fixed_grant_comes_from_general_stock_and_travel_branch_only_takes_food() {
    let mut game = Game::new(1, 0).unwrap();
    game.apply("grain", place(0, 0, "grain_seeds")).unwrap();
    resolve(&mut game, "grain");
    let view = game.observe(0).unwrap();
    let receipt = view
        .trace
        .iter()
        .find(|e| e.stage == Stage::GoodsReceiveBody)
        .unwrap();
    assert_eq!(receipt.goods[0].from, GoodsSource::GeneralStock);
    assert_eq!(receipt.goods[0].cause.space, "grain_seeds");
    game.apply("travel", place(1, 0, "p5_build_room_or_traveling_players"))
        .unwrap();
    resolve(&mut game, "travel");
    assert_eq!(amount(&game, 1, Good::Food), 4);
    assert_eq!(
        accumulated(&game, "p5_build_room_or_traveling_players", Good::Food),
        0
    );
}

#[test]
fn every_pending_stage_survives_serde_restore_exactly() {
    let mut original = Game::new(551, 2).unwrap();
    original
        .apply("place", place(2, 1, "p5_reed_stone_wood"))
        .unwrap();
    for step in 0..20 {
        let serialized = serde_json::to_string(&original).unwrap();
        let mut restored: Game = serde_json::from_str(&serialized).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored, original);
        if original.observe(2).unwrap().pending.is_none() {
            break;
        }
        let id = format!("step-{step}");
        assert_eq!(
            original.apply(&id, Command::Advance).unwrap(),
            restored.apply(&id, Command::Advance).unwrap()
        );
        assert_eq!(original, restored);
    }
    assert!(original.observe(2).unwrap().pending.is_none());
}

#[test]
fn invalid_commands_are_transactional_and_unsupported_actions_are_explicit() {
    let mut game = Game::new(1, 0).unwrap();
    let bad = [
        place(5, 0, "forest"),
        place(0, 2, "forest"),
        place(1, 0, "forest"),
        place(0, 0, "missing"),
        place(0, 0, "build_rooms_or_stables"),
        Command::Advance,
        Command::Undo { player: 0 },
    ];
    for command in bad {
        let before = game.clone();
        assert!(game.apply("rejected", command).is_err());
        assert_eq!(game, before);
    }
    let unsupported_card = agricola_core::cards::all_metadata()
        .iter()
        .map(|metadata| metadata.id)
        .find(|card| !agricola_core::cards::CardId::IMPLEMENTED.contains(card))
        .expect("metadata contains unsupported cards");
    let before = game.clone();
    assert!(matches!(
        game.apply(
            "unsupported",
            Command::ChooseCard {
                player: 0,
                card: unsupported_card,
                cost: agricola_core::cards::CostChoice::Resources
            }
        ),
        Err(RuleError::UnsupportedAction(_))
    ));
    assert_eq!(game, before);
    game.apply("place", place(0, 0, "forest")).unwrap();
    let before = game.clone();
    assert_eq!(
        game.apply("pending", place(0, 1, "fishing")),
        Err(RuleError::ResolutionPending)
    );
    assert_eq!(game, before);
    resolve(&mut game, "resolve");
    let before = game.clone();
    assert!(matches!(
        game.apply("occupied", place(1, 0, "forest")),
        Err(RuleError::OccupiedSpace(_))
    ));
    assert_eq!(game, before);
}

#[test]
fn duplicate_commands_are_idempotent_including_after_undo() {
    let mut game = Game::new(2, 0).unwrap();
    let command = place(0, 0, "forest");
    let first = game.apply("place", command.clone()).unwrap();
    let before = game.clone();
    assert_eq!(game.apply("place", command.clone()).unwrap(), first);
    assert_eq!(game, before);
    assert!(matches!(
        game.apply("place", Command::Advance),
        Err(RuleError::CommandIdConflict(_))
    ));
    assert_eq!(game, before);
    resolve(&mut game, "resolve");
    game.apply("undo", Command::Undo { player: 0 }).unwrap();
    let undone = game.clone();
    assert_eq!(game.apply("place", command).unwrap(), first);
    assert_eq!(game, undone);
    assert_eq!(amount(&game, 0, Good::Wood), 0);
    game.validate().unwrap();
}

#[test]
fn undo_restores_whole_attempt_and_ids_are_never_reused() {
    for advances in [0, 2, 6, 9, 12] {
        let mut game = Game::new(4, 0).unwrap();
        let initial = game.observe(0).unwrap();
        game.apply("first", place(0, 0, "forest")).unwrap();
        let first_id = game.observe(0).unwrap().pending.unwrap().action_event_id;
        for i in 0..advances {
            game.apply(&format!("a-{i}"), Command::Advance).unwrap();
        }
        game.apply("undo", Command::Undo { player: 0 }).unwrap();
        assert_eq!(game.observe(0).unwrap(), initial);
        game.apply("second", place(0, 1, "forest")).unwrap();
        assert!(game.observe(0).unwrap().pending.unwrap().action_event_id > first_id);
        resolve(&mut game, "b");
        assert_eq!(amount(&game, 0, Good::Wood), 3);
        game.validate().unwrap();
    }
}

#[test]
fn other_player_choice_is_an_undo_barrier_even_if_their_choice_is_undone() {
    let mut game = Game::new(3, 0).unwrap();
    game.apply("p0", place(0, 0, "forest")).unwrap();
    resolve(&mut game, "p0");
    game.apply("p1", place(1, 0, "fishing")).unwrap();
    let before = game.clone();
    assert_eq!(
        game.apply("p0-undo", Command::Undo { player: 0 }),
        Err(RuleError::UndoUnavailable)
    );
    assert_eq!(game, before);
    game.apply("p1-undo", Command::Undo { player: 1 }).unwrap();
    assert_eq!(
        game.apply("p0-undo", Command::Undo { player: 0 }),
        Err(RuleError::UndoUnavailable)
    );
    assert_eq!(amount(&game, 0, Good::Wood), 3);
    game.validate().unwrap();
}

#[test]
fn changing_start_player_does_not_reorder_current_round() {
    let mut game = Game::new(5, 3).unwrap();
    game.apply("p3", place(3, 0, "forest")).unwrap();
    resolve(&mut game, "p3");
    game.apply("p4", place(4, 0, "starting_player")).unwrap();
    resolve(&mut game, "p4");
    let view = game.observe(0).unwrap();
    assert_eq!(view.starting_player, 4);
    assert_eq!(view.round_starting_player, 3);
    assert_eq!(view.current_player, Some(0));
    assert!(!view.trace.iter().any(|event| {
        event.space == "starting_player"
            && event
                .operation
                .as_ref()
                .is_some_and(|op| op.target == "goods-take")
    }));
    game.apply("undo", Command::Undo { player: 4 }).unwrap();
    assert_eq!(game.observe(0).unwrap().starting_player, 3);
    assert_eq!(game.observe(0).unwrap().current_player, Some(4));
}

#[test]
fn observation_never_contains_seed_or_unrevealed_round_cards() {
    let game = Game::new(12345, 0).unwrap();
    let observed = serde_json::to_value(game.observe(4).unwrap()).unwrap();
    let text = observed.to_string();
    fn contains_key(value: &serde_json::Value, key: &str) -> bool {
        match value {
            serde_json::Value::Object(entries) => {
                entries.contains_key(key) || entries.values().any(|value| contains_key(value, key))
            }
            serde_json::Value::Array(entries) => {
                entries.iter().any(|value| contains_key(value, key))
            }
            _ => false,
        }
    }
    assert!(!contains_key(&observed, "seed"));
    assert!(!contains_key(&observed, "round_order"));
    assert!(observed["future_round_order"].is_null());
    for hidden in [
        "stone_1",
        "stone_2",
        "wild_boar",
        "family_growth_without_room",
        "renovate_then_fences",
    ] {
        assert!(!text.contains(hidden), "leaked {hidden}");
    }
    let stage_one = ["sheep", "fences", "sow_and_bake", "major_or_minor"];
    let spaces = observed["spaces"].as_array().unwrap();
    assert_eq!(
        spaces
            .iter()
            .filter(|s| stage_one.contains(&s["id"].as_str().unwrap()))
            .count(),
        1
    );
    assert!(matches!(game.observe(5), Err(RuleError::InvalidPlayer(5))));
}

#[test]
fn seeded_shuffle_stays_inside_stages_and_is_reproducible() {
    let original = Game::new(9123, 0).unwrap();
    assert_eq!(original, Game::new(9123, 0).unwrap());
    let stages = [
        vec!["sheep", "fences", "sow_and_bake", "major_or_minor"],
        vec![
            "stone_1",
            "family_growth_then_minor",
            "renovate_then_improvement",
        ],
        vec!["vegetable", "wild_boar"],
        vec!["stone_2", "cattle"],
        vec!["plow_and_sow", "family_growth_without_room"],
        vec!["renovate_then_fences"],
    ];
    for seed in [0, 1, 27, 9123, u64::MAX] {
        let saved = serde_json::to_value(Game::new(seed, 0).unwrap()).unwrap();
        let deck = saved["round_order"].as_array().unwrap();
        let mut start = 0;
        for stage in &stages {
            let mut actual: Vec<_> = deck[start..start + stage.len()]
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();
            let mut expected = stage.clone();
            actual.sort();
            expected.sort();
            assert_eq!(actual, expected);
            start += stage.len();
        }
    }
}

#[test]
fn clone_branches_are_independent_and_ten_placements_stop_without_score() {
    let initial = Game::new(44, 0).unwrap();
    let mut game = initial.clone();
    let mut placements = 0;
    let mut commands = 0;
    while game.observe(0).unwrap().phase != Phase::WorkPhaseComplete {
        let command = game.recommend().expect("first work phase has a legal move");
        if let Command::Place { player, worker, .. } = &command {
            assert_eq!(*player, placements % 5);
            assert_eq!(*worker, placements / 5);
            placements += 1;
        }
        game.apply_bot(&format!("bot-{commands}"), command).unwrap();
        commands += 1;
        assert!(commands < 200);
    }
    let view = game.observe(0).unwrap();
    assert_eq!(placements, 10);
    assert_eq!(view.phase, Phase::WorkPhaseComplete);
    assert_eq!(view.current_player, None);
    assert_eq!(view.legal_actions, vec![Command::Advance]);
    assert!(
        view.players
            .iter()
            .all(|p| p.workers.iter().all(Option::is_some))
    );
    let serialized = serde_json::to_value(&view).unwrap();
    for key in ["score", "winner", "game_finished"] {
        assert!(serialized.get(key).is_none());
    }
    assert_eq!(initial, Game::new(44, 0).unwrap());
    assert!(matches!(
        game.apply("one-more", place(0, 0, "forest")),
        Err(RuleError::InvalidDecision(_))
    ));
    game.validate().unwrap();
    assert_eq!(
        game.apply_bot("undo-last", Command::Undo { player: 4 }),
        Err(RuleError::BotUndoForbidden)
    );
    assert_eq!(
        game.apply("human-undo-last", Command::Undo { player: 4 }),
        Err(RuleError::UndoUnavailable)
    );
    assert_eq!(game.observe(0).unwrap().phase, Phase::WorkPhaseComplete);
    assert_eq!(game.observe(0).unwrap().current_player, None);
    let mut expected = game.clone();
    advance_automatic(&mut expected, "first-work-normalize");
    assert_eq!(
        canonical_gameplay(serde_json::to_value(expected.observe_bot(0).unwrap()).unwrap()),
        canonical_gameplay(
            serde_json::to_value(game.record().replay().unwrap().observe(0).unwrap()).unwrap()
        )
    );
}

#[test]
fn snapshot_schema_accepts_only_current_version() {
    let game = Game::new(123, 0).unwrap();
    let current = serde_json::to_value(&game).unwrap();
    assert_eq!(current["schema_version"], json!(239));
    let restored: Game = serde_json::from_value(current.clone()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);

    for version in [0, 237, 238, 240, u32::MAX] {
        let mut value = current.clone();
        value["schema_version"] = json!(version);
        let incompatible: Game = serde_json::from_value(value).unwrap();
        assert!(
            matches!(incompatible.validate(), Err(RuleError::InvalidSnapshot(_))),
            "incompatible schema {version} was accepted"
        );
    }
    let mut missing = current;
    missing.as_object_mut().unwrap().remove("schema_version");
    assert!(serde_json::from_value::<Game>(missing).is_err());
}

#[test]
fn external_snapshot_validation_rejects_tampered_results_and_checkpoints() {
    let mut game = Game::new(123, 0).unwrap();
    game.apply("place", place(0, 0, "forest")).unwrap();
    resolve(&mut game, "step");
    let clean = serde_json::to_value(game).unwrap();
    let mutations: Vec<fn(&mut Value)> = vec![
        |v| v["state"]["players"][0]["inventory"]["wood"] = json!(999),
        |v| v["round_order"][13] = json!("sheep"),
        |v| v["undo"]["state"]["players"][0]["inventory"]["wood"] = json!(9),
        |v| v["next_event_id"] = json!(1),
        |v| v["ledger"][0]["transition"]["current_player"] = json!(4),
    ];
    for mutate in mutations {
        let mut value = clean.clone();
        mutate(&mut value);
        let damaged: Game = serde_json::from_value(value).unwrap();
        assert!(matches!(
            damaged.validate(),
            Err(RuleError::InvalidSnapshot(_))
        ));
    }
}

#[test]
fn wire_commands_use_explicit_snake_case_tags() {
    assert_eq!(
        serde_json::to_value(place(0, 1, "forest")).unwrap(),
        json!({"type":"place", "player":0, "worker":1, "space":"forest"})
    );
    assert_eq!(
        serde_json::to_value(Command::Advance).unwrap(),
        json!({"type":"advance"})
    );
    assert_eq!(
        serde_json::to_value(Command::Undo { player: 1 }).unwrap(),
        json!({"type":"undo", "player":1})
    );
    assert!(serde_json::from_value::<Command>(json!({"type":"advance", "typo": true})).is_err());
}

#[test]
fn bot_undo_is_rejected_before_idempotency_and_source_cannot_change() {
    let mut game = Game::new(4, 0).unwrap();
    game.apply("human-place", place(0, 0, "forest")).unwrap();
    let pending = game.clone();
    assert_eq!(
        game.apply_bot("human-place", place(0, 0, "forest")),
        Err(RuleError::CommandIdConflict("human-place".into()))
    );
    assert_eq!(game, pending);
    assert_eq!(game.observe(0).unwrap().undo_available_for, Some(0));
    assert_eq!(game.observe_bot(0).unwrap().undo_available_for, None);
    assert!(game.observe_bot(5).is_err());
    game.apply("human-undo", Command::Undo { player: 0 })
        .unwrap();
    let undone = game.clone();
    for id in ["human-undo", "new-undo", ""] {
        assert_eq!(
            game.apply_bot(id, Command::Undo { player: 0 }),
            Err(RuleError::BotUndoForbidden)
        );
        assert_eq!(game, undone);
    }
    game.validate().unwrap();
}

#[test]
fn bot_moves_create_no_undo_window_and_takeover_closes_human_window() {
    let mut game = Game::new(4, 0).unwrap();
    let placed = game.apply_bot("bot-place", place(0, 0, "forest")).unwrap();
    assert_eq!(game.observe(0).unwrap().undo_available_for, None);
    assert_eq!(
        game.apply_bot("bot-place", place(0, 0, "forest")).unwrap(),
        placed
    );
    assert_eq!(
        game.apply("bot-place", place(0, 0, "forest")),
        Err(RuleError::CommandIdConflict("bot-place".into()))
    );
    resolve(&mut game, "human-advance");
    assert_eq!(
        game.apply("undo-bot", Command::Undo { player: 0 }),
        Err(RuleError::UndoUnavailable)
    );
    game.apply("human-place", place(1, 0, "grain_seeds"))
        .unwrap();
    let before = game.clone();
    assert!(
        game.apply_bot("invalid-takeover", place(1, 1, "forest"))
            .is_err()
    );
    assert_eq!(game, before);
    game.apply_bot("takeover", Command::Advance).unwrap();
    assert_eq!(game.observe(0).unwrap().undo_available_for, None);
    assert_eq!(
        game.apply("undo-takeover", Command::Undo { player: 1 }),
        Err(RuleError::UndoUnavailable)
    );
    resolve(&mut game, "finish-takeover");
    game.validate().unwrap();
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    assert_eq!(game.record().commands[0].source, CommandSource::Bot);
}

fn canonical_gameplay(mut view: Value) -> Value {
    fn canonicalize(
        value: &mut Value,
        event_ids: &mut BTreeMap<u64, usize>,
        bundle_ids: &mut BTreeMap<u64, usize>,
        reservation_ids: &mut BTreeMap<u64, usize>,
    ) {
        match value {
            Value::Object(map) => {
                map.remove("undo_available_for");
                map.remove("undo_barrier_warning");
                let reservation_object = map.contains_key("source_played_round")
                    && map.contains_key("status")
                    || map.get("kind") == Some(&json!("reservation"));
                for (key, value) in map.iter_mut() {
                    let Some(raw) = value.as_u64() else {
                        continue;
                    };
                    let (namespace, ids) = if matches!(
                        key.as_str(),
                        "event_id"
                            | "parent_event_id"
                            | "work_turn_event_id"
                            | "action_event_id"
                            | "take_event_id"
                            | "receive_event_id"
                            | "activation_event_id"
                            | "cause_event_id"
                            | "trigger_event_id"
                            | "opportunity_id"
                            | "source_activation_event_id"
                            | "frame_id"
                            | "instance_id"
                    ) {
                        ("event", &mut *event_ids)
                    } else if key == "bundle_id" {
                        ("bundle", &mut *bundle_ids)
                    } else if key == "reservation_id" || key == "id" && reservation_object {
                        ("reservation", &mut *reservation_ids)
                    } else {
                        continue;
                    };
                    let next = ids.len();
                    let canonical = *ids.entry(raw).or_insert(next);
                    *value = Value::String(format!("{namespace}:{canonical}"));
                }
                for value in map.values_mut() {
                    canonicalize(value, event_ids, bundle_ids, reservation_ids);
                }
            }
            Value::Array(values) => values
                .iter_mut()
                .for_each(|value| canonicalize(value, event_ids, bundle_ids, reservation_ids)),
            _ => {}
        }
    }
    canonicalize(
        &mut view,
        &mut BTreeMap::new(),
        &mut BTreeMap::new(),
        &mut BTreeMap::new(),
    );
    view
}

#[test]
fn record_discards_an_attempt_at_every_stage_and_replays_replacement() {
    for steps in 0..=12 {
        let mut game = Game::new(17, 0).unwrap();
        game.apply("abandoned-place", place(0, 0, "forest"))
            .unwrap();
        for step in 0..steps {
            game.apply(&format!("abandoned-step-{step}"), Command::Advance)
                .unwrap();
        }
        game.apply("undo", Command::Undo { player: 0 }).unwrap();
        assert!(game.record().commands.is_empty());
        let mut expected = Game::new(17, 0).unwrap();
        advance_automatic(&mut expected, "empty-record-normalize");
        assert_eq!(
            game.record().replay().unwrap().observe(0).unwrap(),
            expected.observe_bot(0).unwrap()
        );
        game.apply("surviving-place", place(0, 0, "p5_reed_stone_wood"))
            .unwrap();
        game.apply("surviving-step", Command::Advance).unwrap();
        let record = game.record();
        assert_eq!(record.commands.len(), 1);
        assert!(
            record
                .commands
                .iter()
                .all(|entry| entry.id.starts_with("surviving-"))
        );
        let replayed = record.replay().unwrap();
        let mut expected = game.clone();
        advance_automatic(&mut expected, "partial-record-normalize");
        assert_eq!(
            canonical_gameplay(serde_json::to_value(expected.observe_bot(0).unwrap()).unwrap()),
            canonical_gameplay(serde_json::to_value(replayed.observe(0).unwrap()).unwrap())
        );
        assert_eq!(replayed.record(), record);
        game.validate().unwrap();
        replayed.validate().unwrap();
    }
}

#[test]
fn record_keeps_prior_player_moves_across_repeated_undo_and_choice_barrier() {
    let mut game = Game::new(8, 0).unwrap();
    game.apply("kept-place", place(0, 0, "forest")).unwrap();
    resolve(&mut game, "kept-step");
    let kept = game.record();
    for attempt in 0..3 {
        game.apply(
            &format!("discarded-place-{attempt}"),
            place(1, 0, "grain_seeds"),
        )
        .unwrap();
        resolve(&mut game, &format!("discarded-step-{attempt}"));
        game.apply(
            &format!("discarded-undo-{attempt}"),
            Command::Undo { player: 1 },
        )
        .unwrap();
        assert_eq!(game.record(), kept);
        assert_eq!(
            game.apply(
                &format!("invalid-undo-{attempt}"),
                Command::Undo { player: 0 }
            ),
            Err(RuleError::UndoUnavailable)
        );
    }
    let before_retry = game.clone();
    game.apply("discarded-place-0", place(1, 0, "grain_seeds"))
        .unwrap();
    assert_eq!(game, before_retry);
    game.apply_bot("bot-survivor", place(1, 0, "grain_seeds"))
        .unwrap();
    resolve(&mut game, "kept-bot-step");
    let record = game.record();
    assert!(
        record
            .commands
            .iter()
            .all(|entry| !entry.id.starts_with("discarded"))
    );
    let replayed = record.replay().unwrap();
    assert_eq!(
        canonical_gameplay(serde_json::to_value(game.observe_bot(0).unwrap()).unwrap()),
        canonical_gameplay(serde_json::to_value(replayed.observe(0).unwrap()).unwrap())
    );
    assert_eq!(replayed.record(), record);
    game.validate().unwrap();
    replayed.validate().unwrap();
}

#[test]
fn imported_record_uses_provenance_ids_only_and_rejects_unknown_fields() {
    let record = GameRecord {
        rules_revision: None,
        seed: 0,
        decks: agricola_core::Deck::BASE.to_vec(),
        starting_player: 0,
        commands: vec![RecordedDecision {
            id: "place".into(),
            command: RecordDecision::Place {
                player: 0,
                worker: 0,
                space: "forest".into(),
            },
            source: CommandSource::Human,
        }],
    };
    record.replay().unwrap().validate().unwrap();
    let mut raw = serde_json::to_value(&record).unwrap();
    raw["extra"] = json!(true);
    assert!(serde_json::from_value::<GameRecord>(raw).is_err());
    let mut raw = serde_json::to_value(&record).unwrap();
    raw["commands"][0]["extra"] = json!(true);
    assert!(serde_json::from_value::<GameRecord>(raw).is_err());
    let mut raw = serde_json::to_value(&record).unwrap();
    raw["commands"][0]["command"]["allocator_start"] = json!(5);
    assert!(serde_json::from_value::<GameRecord>(raw).is_err());
}
