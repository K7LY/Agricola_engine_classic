#[allow(dead_code)]
mod support;

use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use std::process::Command;
use support::Game;

const ROBBER: &str = "107011";
const OWNER: usize = 2;
const FILLER: &[&str] = &[
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_wood_4",
    "p5_clay_3",
    "grain_seeds",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn normal_deal() -> Game {
    let seed = (0..256)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap()
                .hands[OWNER]
                .contains(&CardId::Robber)
        })
        .expect("a bounded normal E/Cz deal gives the starting player Robber");
    let mut game = Game::new_with_decks_and_starting_player(seed, "e,cz", OWNER);
    let own = game.cli_for(OWNER, &["show"]);
    assert_eq!(own["decks"], json!(["cz", "e"]));
    assert!(
        own["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(ROBBER))
    );
    game
}

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..900 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = [
            "advance",
            "finish_timing",
            "finish_action",
            "choose_traveling_players",
        ]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .or_else(|| {
            actions.iter().find(|action| {
                action["type"] == "place" && FILLER.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Robber route stopped in round {}, phase {}, pending stage {}",
                game.observation["round"],
                game.observation["phase"],
                game.observation["pending"]["next_stage"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Robber route exceeded its two-round continuation bound");
}

fn turn(game: &mut Game, round: u8, used: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == OWNER
            && settled(view)
            && view["players"][OWNER]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|worker| !worker.is_null())
                .count()
                == used
    });
}

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][OWNER]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn owned(view: &Value) -> bool {
    view["cards"]["owned"][OWNER]
        .as_array()
        .unwrap()
        .contains(&json!(ROBBER))
}

fn retry(game: &mut Game, args: &[&str]) -> Value {
    let first = game.cli_for(OWNER, args);
    let saved = fs::read(&game.save).unwrap();
    equal(
        &game.cli_for(OWNER, args),
        &first,
        "CLI retry changed the accepted response",
    );
    game.cli_apply_for(OWNER, args);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "retry changed the save"
    );
    game.restart();
    game.cli_apply_for(OWNER, args);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "restart retry changed the save"
    );
    game.restart();
    first
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before = game.cli_for(OWNER, &["show"]);
    let rejected = game.request(json!({
        "id":id, "method":"apply", "viewer":OWNER, "command":command
    }));
    assert_eq!(rejected["ok"], false, "{id} was unexpectedly accepted");
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "{id} changed the save"
    );
    equal(
        &game.cli_for(OWNER, &["show"]),
        &before,
        "rejection changed the complete observation",
    );
    game.restart();
}

fn skip_command(game: &mut Game, good: &str) -> Value {
    let own = game.cli_for(OWNER, &["show"]);
    let choices: Vec<_> = own["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["type"] == "skip_work_turn")
        .collect();
    assert_eq!(choices.len(), 2);
    let command = choices
        .into_iter()
        .find(|action| action["good"] == good)
        .unwrap()
        .clone();
    let typed: agricola_core::Command = serde_json::from_value(command.clone()).unwrap();
    assert_eq!(serde_json::to_value(typed).unwrap(), command);
    command
}

fn skip(game: &mut Game, command: &Value, id: &str) {
    let source = command["source"].to_string();
    let result = retry(
        game,
        &[
            "skip-work-turn",
            "--player",
            &OWNER.to_string(),
            "--source",
            &source,
            "--good",
            command["good"].as_str().unwrap(),
            "--id",
            id,
        ],
    );
    assert_eq!(result["observation"]["current_player"], OWNER);
}

fn observe(game: &mut Game, viewer: usize) -> Value {
    let reply = game.request(json!({"id":"robber-observe","method":"observe","player":viewer}));
    assert_eq!(reply["ok"], true);
    reply["result"].clone()
}
fn equal(left: &Value, right: &Value, context: &str) {
    assert!(left == right, "{context}");
}
fn recovered_core(game: &Game) -> agricola_core::Game {
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let mut core = agricola_core::Game::with_decks(
        save["seed"].as_u64().unwrap(),
        save["starting_player"].as_u64().unwrap() as usize,
        serde_json::from_value(save["decks"].clone()).unwrap(),
    )
    .unwrap();
    for entry in save["recovery_commands"].as_array().unwrap() {
        assert_eq!(entry["source"], "human");
        core.apply(
            entry["id"].as_str().unwrap(),
            serde_json::from_value(entry["command"].clone()).unwrap(),
        )
        .unwrap();
    }
    core.validate().unwrap();
    core
}

fn checkpoint(game: &mut Game) -> Value {
    let core = recovered_core(game);
    let snapshot = serde_json::to_value(&core).unwrap();
    let restored: agricola_core::Game = serde_json::from_value(snapshot.clone()).unwrap();
    restored.validate().unwrap();
    equal(
        &serde_json::to_value(restored).unwrap(),
        &snapshot,
        "roundtrip changed the complete Core game",
    );
    equal(
        &serde_json::to_value(core.record()).unwrap(),
        &game.cli_for(OWNER, &["record"]),
        "recovery changed the complete public record",
    );
    for viewer in 0..5 {
        equal(
            &serde_json::to_value(core.observe(viewer).unwrap()).unwrap(),
            &observe(game, viewer),
            "recovery changed a complete observation",
        );
    }
    game.restart();
    equal(
        &serde_json::to_value(recovered_core(game)).unwrap(),
        &snapshot,
        "restart changed the complete Core game",
    );
    snapshot
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn assert_replay(game: &mut Game) -> Value {
    let saved = fs::read(&game.save).unwrap();
    let record = game.cli_for(OWNER, &["record"]);
    let wire = serde_json::to_string(&record).unwrap();
    for private_id in [
        "instance_id",
        "activation_event_id",
        "source_activation_event_id",
        "lease_event_id",
        "jack_activation_event_id",
    ] {
        assert!(
            !wire.contains(private_id),
            "public decisions contain a private activation ID"
        );
    }
    let path = game.save.with_file_name("robber-public-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed.replay().unwrap();
    replayed.validate().unwrap();
    equal(
        &serde_json::to_value(replayed.record()).unwrap(),
        &record,
        "Core replay changed the complete public record",
    );

    // ReplayResult hides its Game, so use public commands to compare every state field.
    let mut core =
        agricola_core::Game::with_decks(typed.seed, typed.starting_player, typed.decks.clone())
            .unwrap();
    let mut next_id = 0;
    for entry in typed.commands.iter().map(Some).chain(std::iter::once(None)) {
        while core.automatic_advance_available() {
            core.apply_bot(
                &format!("robber-public-replay-{next_id}"),
                agricola_core::Command::Advance,
            )
            .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("robber-public-replay-{next_id}"), command)
                .unwrap();
            next_id += 1;
        }
    }
    core.validate().unwrap();
    equal(
        &serde_json::to_value(&core).unwrap()["state"],
        &serde_json::to_value(recovered_core(game)).unwrap()["state"],
        "public decisions changed the complete state",
    );
    for viewer in 0..5 {
        let live = without_undo_ui(observe(game, viewer));
        let replay = game.cli_for(viewer, &["replay"]);
        equal(
            &without_undo_ui(replay["observation"].clone()),
            &live,
            "CLI replay changed a complete observation",
        );
        equal(
            &replay["record"],
            &record,
            "CLI replay changed the complete public record",
        );
        equal(
            &game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]),
            &replay,
            "external public record changed replay",
        );
        equal(
            &without_undo_ui(serde_json::to_value(replayed.observe(viewer).unwrap()).unwrap()),
            &live,
            "Core replay changed a complete observation",
        );
    }
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    record
}

fn settle_skip(game: &mut Game, before: &Value, command: &Value) {
    let good = command["good"].as_str().unwrap();
    let first_event = before["lifecycle_trace"].as_array().unwrap().len();
    for _ in 0..100 {
        let own = game.cli_for(OWNER, &["show"]);
        assert_eq!(
            own["players"][OWNER]["workers"],
            before["players"][OWNER]["workers"]
        );
        assert_eq!(own["spaces"], before["spaces"]);
        assert_eq!(
            own["trace"], before["trace"],
            "skip fabricated a placement or action"
        );
        let receipt_happened = own["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .skip(first_event)
            .any(|event| event["result"]["type"] == "work_turn_skip_receipt");
        if !receipt_happened {
            assert_eq!(
                own["current_player"], OWNER,
                "handoff preceded the goods receipt"
            );
            assert_eq!(stock(&own, good), stock(before, good));
        }
        if settled(&own) {
            assert_eq!(own["current_player"], (OWNER + 1) % 5);
            assert_eq!(stock(&own, good), stock(before, good) + 1);
            let events = &own["lifecycle_trace"].as_array().unwrap()[first_event..];
            let bodies: Vec<_> = events
                .iter()
                .filter(|event| {
                    event["boundary"].is_null() && event["result"]["type"] == "work_turn_skipped"
                })
                .collect();
            assert_eq!(bodies.len(), 1);
            assert!(bodies[0]["boundary"].is_null());
            assert_eq!(bodies[0]["actor"], OWNER);
            assert_eq!(bodies[0]["result"]["source"], command["source"]);
            assert_eq!(bodies[0]["result"]["good"], good);
            let after: Vec<_> = events
                .iter()
                .filter(|event| {
                    event["boundary"] == "after" && event["operation"] == bodies[0]["operation"]
                })
                .collect();
            assert_eq!(after.len(), 1);
            assert_eq!(after[0]["result"], bodies[0]["result"]);
            let receipts: Vec<_> = events
                .iter()
                .filter(|event| event["subject"]["type"] == "work_turn_skip_receipt")
                .collect();
            assert_eq!(
                receipts.len(),
                3,
                "receipt must pass Before, Body and After"
            );
            assert_eq!(receipts[0]["boundary"], "before");
            assert!(receipts[1]["boundary"].is_null());
            assert_eq!(receipts[2]["boundary"], "after");
            for event in &receipts {
                assert_eq!(event["subject"]["source"], command["source"]);
                assert_eq!(
                    event["subject"]["skip_event_id"],
                    bodies[0]["operation"]["event_id"]
                );
                assert_eq!(
                    event["operation"]["parent_event_id"],
                    bodies[0]["operation"]["event_id"]
                );
            }
            let mut goods = serde_json::Map::new();
            goods.insert(good.into(), json!(1));
            assert_eq!(receipts[1]["result"]["goods"], Value::Object(goods));
            assert_eq!(receipts[1]["result"]["type"], "work_turn_skip_receipt");
            assert_eq!(receipts[1]["result"]["source"], command["source"]);
            assert_eq!(
                receipts[1]["result"]["skip_event_id"],
                bodies[0]["operation"]["event_id"]
            );
            return;
        }
        if own["lifecycle"]["subject"]["type"] == "work_turn_skip_receipt"
            && own["lifecycle"]["boundary"].is_null()
        {
            checkpoint(game);
            retry(
                game,
                &["advance", "--id", &format!("robber-earned-{good}-reward")],
            );
            continue;
        }
        let continuation = game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|action| action["type"] == "advance" || action["type"] == "finish_timing")
            .expect("skip must expose its next normal continuation")
            .clone();
        game.apply(continuation);
        game.restart();
    }
    panic!("Robber receipt did not hand off");
}

#[test]
fn robber_normal_e_cz_deal_pays_occupation_fee_and_skips_with_retry_undo_replay_and_privacy() {
    let mut game = normal_deal();
    turn(&mut game, 1, 0);
    let opening = game.cli_for(OWNER, &["show"]);
    assert!(
        opening["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["type"] != "skip_work_turn")
    );
    let private_cards: Vec<_> = opening["cards"]["hand"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| *card != ROBBER)
        .cloned()
        .collect();
    game.place("p5_occupation_or_family_growth");
    retry(
        &mut game,
        &[
            "choose-card",
            "--player",
            "2",
            "--card",
            ROBBER,
            "--cost",
            r#"{"kind":"resources"}"#,
            "--id",
            "robber-play",
        ],
    );
    drive_until(&mut game, |view| {
        view["pending"]["next_stage"] == "card_payment_body" && view["lifecycle"].is_null()
    });
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    assert_eq!(stock(&game.observation, "food"), stock(&opening, "food"));
    retry(&mut game, &["advance", "--id", "robber-pay-occupation-fee"]);
    assert_eq!(
        stock(&game.observation, "food"),
        stock(&opening, "food") - 1
    );
    assert!(!owned(&game.observation));
    drive_until(&mut game, settled);
    assert!(owned(&game.cli_for(OWNER, &["show"])));
    let activation: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "card_body"
                && event["actor"] == OWNER
                && event["card"]["card"] == ROBBER
        })
        .collect();
    assert_eq!(activation.len(), 1);
    assert_eq!(activation[0]["card"]["payment"], json!({"food":1}));
    let activation_event = activation[0]["operation"]["event_id"].clone();

    turn(&mut game, 2, 0);
    let before = game.cli_for(OWNER, &["show"]);
    assert!(
        before["players"][OWNER]["workers"]
            .as_array()
            .unwrap()
            .iter()
            .all(Value::is_null)
    );
    let wood = skip_command(&mut game, "wood");
    assert_eq!(
        wood["source"],
        json!({"kind":"physical","source":{"card":ROBBER,"owner":OWNER,"activation_event_id":activation_event}})
    );
    for (field, value) in [
        ("owner", json!(0)),
        ("card", json!("107004")),
        ("round", json!(2)),
        (
            "activation_event_id",
            json!(
                wood["source"]["source"]["activation_event_id"]
                    .as_u64()
                    .unwrap()
                    + 1
            ),
        ),
    ] {
        let mut invalid = wood.clone();
        invalid["source"]["source"][field] = value;
        reject(&mut game, &format!("robber-wrong-source-{field}"), invalid);
    }
    for (id, field, value) in [
        ("robber-wrong-player", "player", json!(3)),
        ("robber-wrong-good", "good", json!("stone")),
        ("robber-unknown-field", "extra", json!(true)),
        (
            "robber-malformed-source",
            "source",
            json!({"card":ROBBER,"owner":OWNER}),
        ),
    ] {
        let mut invalid = wood.clone();
        invalid[field] = value;
        reject(&mut game, id, invalid);
    }
    let saved = fs::read(&game.save).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_agricola"))
        .arg("--save")
        .arg(&game.save)
        .args([
            "skip-work-turn",
            "--player",
            "2",
            "--source",
            &wood["source"].to_string(),
            "--good",
            "stone",
            "--id",
            "robber-cli-invalid-good",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid value 'stone'"));
    assert_eq!(fs::read(&game.save).unwrap(), saved);

    skip(&mut game, &wood, "robber-skip-wood");
    settle_skip(&mut game, &before, &wood);
    checkpoint(&mut game);
    assert_replay(&mut game);

    turn(&mut game, 2, 0);
    let second_turn = game.cli_for(OWNER, &["show"]);
    assert!((0..5).any(|player| {
        player != OWNER
            && second_turn["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .any(Value::is_null)
    }));
    assert!(
        second_turn["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["type"] != "skip_work_turn")
    );
    reject(&mut game, "robber-cannot-skip-twice", wood);
    assert_eq!(
        game.cli_for(OWNER, &["show"])["players"][OWNER]["workers"],
        json!([null, null])
    );
    let place = second_turn["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "place" && FILLER.contains(&action["space"].as_str().unwrap())
        })
        .unwrap()
        .clone();
    game.apply(place);
    game.settle();
    assert_eq!(
        game.cli_for(OWNER, &["show"])["players"][OWNER]["workers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|worker| !worker.is_null())
            .count(),
        1
    );
    game.restart();

    turn(&mut game, 3, 0);
    let before_food = game.cli_for(OWNER, &["show"]);
    let before_state = checkpoint(&mut game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    let food = skip_command(&mut game, "food");
    skip(&mut game, &food, "robber-skip-food");
    settle_skip(&mut game, &before_food, &food);
    let after = game.cli_for(OWNER, &["show"]);
    assert_eq!(stock(&after, "wood"), stock(&before_food, "wood"));
    checkpoint(&mut game);
    let record = assert_replay(&mut game);
    let observer = game.cli_for(0, &["show"]);
    assert_eq!(observer["legal_actions"], json!([]));
    for card in private_cards {
        assert!(
            !observer.to_string().contains(card.as_str().unwrap()),
            "observer saw another player's hand"
        );
    }
    let skips: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "skip_work_turn")
        .collect();
    assert_eq!(skips.len(), 2);
    for (entry, good) in skips.iter().zip(["wood", "food"]) {
        equal(
            &entry["command"],
            &json!({"type":"skip_work_turn","player":OWNER,"source_card":ROBBER,"good":good}),
            "public skip decision changed its semantic source",
        );
    }
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(
        save["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["id"] == "robber-skip-food")
            .count(),
        1
    );

    retry(
        &mut game,
        &["undo", "--player", "2", "--id", "robber-last-undo-food"],
    );
    let undone = checkpoint(&mut game);
    equal(
        &undone["state"],
        &before_state["state"],
        "last Undo changed the complete pre-skip state",
    );
    equal(
        &game.cli_for(OWNER, &["record"]),
        &before_record,
        "last Undo changed the preceding complete record",
    );
    for (viewer, expected) in before_views.iter().enumerate() {
        equal(
            &without_undo_ui(observe(&mut game, viewer)),
            expected,
            "last Undo changed a complete observation",
        );
    }
}
