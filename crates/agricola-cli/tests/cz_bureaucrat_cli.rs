#[allow(dead_code)]
mod support;

use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use support::Game;

const BUREAUCRAT: &str = "107007";
const OWNER: usize = 0;
const VISITOR: usize = 4;
const CHOOSER: usize = 1;
const OCCUPATION: &str = "p5_occupation_or_family_growth";
const FIXED_RECEIPT: &str = "p5_reed_stone_wood";
const FILLER: &[&str] = &[
    "grain_seeds",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_wood_4",
    "p5_clay_3",
    "p5_build_room_or_traveling_players",
];
static NEXT_ACTION: AtomicU64 = AtomicU64::new(0);

fn normal_seed() -> u64 {
    let card = CardId::try_from(107007).unwrap();
    (0..2048)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap()
                .hands[OWNER]
                .contains(&card)
        })
        .expect("a bounded normal E/Cz deal gives Bureaucrat to its owner")
}

fn stable(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn food(view: &Value, player: usize) -> u64 {
    view["players"][player]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0)
}

fn stored(view: &Value) -> u64 {
    view["cards"]["stocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|stock| stock["owner"] == OWNER && stock["card"] == BUREAUCRAT)
        .flat_map(|stock| stock["goods"].as_array().unwrap())
        .filter(|good| *good == "food")
        .count() as u64
}

fn space<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == id)
        .unwrap()
}

fn summary(view: &Value) -> Value {
    let mut actions = BTreeMap::new();
    for action in view["legal_actions"].as_array().unwrap() {
        *actions.entry(action["type"].as_str().unwrap()).or_insert(0) += 1;
    }
    json!({
        "round":view["round"], "phase":view["phase"],
        "current":view["current_player"], "decision":view["decision_player"],
        "stage":view["pending"]["next_stage"],
        "lifecycle":{"target":view["lifecycle"]["operation"]["target"],
            "boundary":view["lifecycle"]["boundary"],
            "subject":view["lifecycle"]["subject"]["type"]},
        "actions":actions
    })
}

fn differing_paths(left: &Value, right: &Value) -> Vec<String> {
    fn walk(left: &Value, right: &Value, path: &str, paths: &mut Vec<String>) {
        if left == right || paths.len() >= 8 {
            return;
        }
        match (left, right) {
            (Value::Object(left), Value::Object(right)) => {
                for key in left
                    .keys()
                    .chain(right.keys().filter(|key| !left.contains_key(*key)))
                {
                    if paths.len() >= 8 {
                        break;
                    }
                    match (left.get(key), right.get(key)) {
                        (Some(left), Some(right)) => {
                            walk(left, right, &format!("{path}/{key}"), paths)
                        }
                        _ => paths.push(format!("{path}/{key}")),
                    }
                }
            }
            (Value::Array(left), Value::Array(right)) => {
                if left.len() != right.len() {
                    paths.push(format!("{path}/length"));
                }
                for (index, (left, right)) in left.iter().zip(right).enumerate() {
                    walk(left, right, &format!("{path}/{index}"), paths);
                }
            }
            _ => paths.push(path.into()),
        }
    }
    let mut paths = Vec::new();
    walk(left, right, "", &mut paths);
    paths
}

fn equal(left: &Value, right: &Value, label: &str) {
    assert!(left == right, "{label}: {:?}", differing_paths(left, right));
}

fn observe(game: &mut Game, player: usize) -> Value {
    let response =
        game.request(json!({"id":"bureaucrat-observe","method":"observe","player":player}));
    assert_eq!(response["ok"], true);
    response["result"].clone()
}

fn apply(game: &mut Game, id: &str, command: Value) {
    let viewer = command["player"]
        .as_u64()
        .or_else(|| game.observation["decision_player"].as_u64())
        .unwrap_or(OWNER as u64) as usize;
    let response =
        game.request(json!({"id":id,"method":"apply","viewer":viewer,"command":command}));
    assert_eq!(response["ok"], true, "Bureaucrat route rejected {id}");
    // Synchronize the shared transport only after the actual request succeeded.
    game.apply_id(id, command);
}

fn drive_until(game: &mut Game, goal: &str, stop: impl Fn(&Value) -> bool) {
    let started = Instant::now();
    let mut recent = Vec::new();
    for _ in 0..1200 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        recent.push(summary(&game.observation));
        if recent.len() > 5 {
            recent.remove(0);
        }
        assert!(
            started.elapsed().as_secs() < 300,
            "Bureaucrat route timed out before {goal}: {}",
            json!(recent)
        );
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = [
            "advance",
            "finish_timing",
            "choose_traveling_players",
            "finish_action",
        ]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .or_else(|| {
            let round = game.observation["round"].as_u64()?;
            let player = game.observation["current_player"].as_u64()? as usize;
            let worker = game.observation["players"][player]["workers"]
                .as_array()?
                .iter()
                .position(Value::is_null)?;
            let planned = match (round, player, worker) {
                (1, OWNER, 0) | (2, OWNER, 1) => Some("day_laborer"),
                (1, OWNER, 1) => Some(OCCUPATION),
                (1, CHOOSER, 1) | (2, VISITOR, 0) | (2, OWNER, 0) => Some("starting_player"),
                (3, OWNER, _) => Some(FIXED_RECEIPT),
                _ => None,
            };
            if let Some(space) = planned {
                actions
                    .iter()
                    .find(|action| action["type"] == "place" && action["space"] == space)
            } else {
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && action["space"]
                            .as_str()
                            .is_some_and(|space| FILLER.contains(&space))
                })
            }
        })
        .unwrap_or_else(|| {
            panic!(
                "Bureaucrat route unavailable before {goal}: {}",
                json!(recent)
            )
        })
        .clone();
        let id = format!(
            "bureaucrat-drive-{}",
            NEXT_ACTION.fetch_add(1, Ordering::Relaxed)
        );
        apply(game, &id, command);
    }
    panic!(
        "Bureaucrat exceeded its bounded route to {goal}: {}",
        json!(recent)
    );
}

fn turn(game: &mut Game, round: u8, player: usize, worker: usize) {
    drive_until(game, "planned ordinary work turn", |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == player
            && stable(view)
            && view["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|worker| !worker.is_null())
                .count()
                == worker
    });
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn retry(game: &mut Game, viewer: usize, args: &[&str]) -> Value {
    let first = game.cli_for(viewer, args);
    let saved = fs::read(&game.save).unwrap();
    let id = args.windows(2).find(|pair| pair[0] == "--id").unwrap()[1];
    let durable: Value = serde_json::from_slice(&saved).unwrap();
    let entries: Vec<_> = durable["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["id"] == id)
        .collect();
    assert_eq!(entries.len(), 1, "{id} was not saved exactly once");
    let command = entries[0]["command"].clone();
    let request = json!({"id":id,"method":"apply","viewer":viewer,"command":command});
    let repeated = game.request(request.clone());
    assert_eq!(repeated["ok"], true);
    equal(&repeated["result"], &first, "resend changed its response");
    game.apply_id(id, command);
    game.restart();
    let restarted = game.request(request);
    assert_eq!(restarted["ok"], true);
    equal(
        &restarted["result"],
        &first,
        "restart resend changed its response",
    );
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "resend changed the save"
    );
    first
}

fn reject(game: &mut Game, viewer: usize, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before = observe(game, viewer);
    let response =
        game.request(json!({"id":id,"method":"apply","viewer":viewer,"command":command}));
    assert_eq!(response["ok"], false, "{id} was accepted");
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "{id} changed the save"
    );
    equal(
        &observe(game, viewer),
        &before,
        &format!("{id} changed the observation"),
    );
}

fn cli_reject(game: &mut Game, args: &[&str]) {
    let saved = fs::read(&game.save).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_agricola"))
        .arg("--save")
        .arg(&game.save)
        .args(args)
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "invalid stored-good CLI syntax was accepted"
    );
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("save is busy"),
        "syntax rejection reached save locking"
    );
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "invalid CLI syntax changed the save"
    );
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn assert_replay(game: &mut Game) -> Value {
    let saved = fs::read(&game.save).unwrap();
    let record = game.cli_for(OWNER, &["record"]);
    let path = game.save.with_file_name("bureaucrat-public-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed.replay().expect("public Bureaucrat decisions replay");
    replayed
        .validate()
        .expect("public Bureaucrat state validates");
    equal(
        &serde_json::to_value(replayed.record()).unwrap(),
        &record,
        "Core replay changed the record",
    );
    for viewer in [OWNER, VISITOR] {
        let live = observe(game, viewer);
        let replay = game.cli_for(viewer, &["replay"]);
        equal(
            &without_undo_ui(replay["observation"].clone()),
            &without_undo_ui(live.clone()),
            "public replay changed the observation",
        );
        equal(&replay["record"], &record, "CLI replay changed the record");
        equal(
            &game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]),
            &replay,
            "external record changed replay",
        );
        equal(
            &without_undo_ui(serde_json::to_value(replayed.observe(viewer).unwrap()).unwrap()),
            &without_undo_ui(live),
            "Core record state changed the observation",
        );
    }
    let mut extra = record.clone();
    extra["storage_balance"] = json!(99);
    assert!(serde_json::from_value::<agricola_core::GameRecord>(extra).is_err());
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "read-only record replay changed the save"
    );
    record
}

fn stored_command(source: &Value, kind: &str, amount: u64) -> Value {
    json!({"type":"use_stored_good","player":OWNER,"source":source,"action":{"type":kind,"amount":amount}})
}

fn payment_subject(source: &Value, amount: u64, deposit: bool) -> Value {
    let card_stock =
        json!({"kind":"card_stock","card":BUREAUCRAT,"activation_event_id":source["event_id"]});
    json!({"type":"stored_good_payment","source":source,"good":"food","amount":amount,
        "from":if deposit {json!({"kind":"player_stock","player":OWNER})} else {card_stock.clone()},
        "to":if deposit {card_stock} else {json!({"kind":"general_stock"})}})
}

fn payment_body(
    game: &mut Game,
    source: &Value,
    amount: u64,
    deposit: bool,
    prefix: &str,
) -> Value {
    let subject = payment_subject(source, amount, deposit);
    drive_until(game, "stored Food payment before", |view| {
        view["lifecycle"]["subject"] == subject && view["lifecycle"]["boundary"] == "before"
    });
    let before = observe(game, OWNER);
    assert_eq!(before["lifecycle"]["actor"], OWNER);
    assert_eq!(before["lifecycle"]["operation"]["target"], "goods-pay");
    retry(
        game,
        OWNER,
        &["advance", "--id", &format!("{prefix}-before")],
    );
    let body = observe(game, OWNER);
    equal(
        &body["lifecycle"]["subject"],
        &subject,
        "payment Body source changed",
    );
    assert!(body["lifecycle"]["boundary"].is_null());
    assert_eq!(food(&body, OWNER), food(&before, OWNER));
    assert_eq!(stored(&body), stored(&before));
    for (field, value) in [
        ("source", source.clone()),
        ("amount", json!(99)),
        ("player", json!(VISITOR)),
    ] {
        let mut invalid = json!({"type":"advance"});
        invalid[field] = value;
        reject(
            game,
            OWNER,
            &format!("{prefix}-forged-body-{field}"),
            invalid,
        );
    }
    retry(game, OWNER, &["advance", "--id", &format!("{prefix}-body")]);
    let paid = observe(game, OWNER);
    equal(
        &paid["lifecycle"]["subject"],
        &subject,
        "payment After source changed",
    );
    assert_eq!(paid["lifecycle"]["boundary"], "after");
    assert_eq!(
        food(&paid, OWNER),
        food(&body, OWNER) - if deposit { amount } else { 0 }
    );
    assert_eq!(
        stored(&paid),
        if deposit {
            stored(&body) + amount
        } else {
            stored(&body) - amount
        }
    );
    equal(
        &paid["trace"],
        &body["trace"],
        "storage payment created a placement or action",
    );
    for player in 1..5 {
        equal(
            &paid["players"][player],
            &body["players"][player],
            "storage payment changed another player",
        );
    }
    let event_id = body["lifecycle"]["operation"]["event_id"].clone();
    let events: Vec<_> = paid["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"]["event_id"] == event_id && event["boundary"].is_null())
        .collect();
    assert_eq!(events.len(), 1);
    equal(
        &events[0]["subject"],
        &subject,
        "successful payment changed source",
    );
    assert_eq!(events[0]["result"]["type"], "stored_good_change");
    equal(
        &events[0]["result"]["source"],
        source,
        "successful payment lost activation",
    );
    assert_eq!(events[0]["result"]["good"], "food");
    assert_eq!(events[0]["result"]["amount"], amount);
    assert_eq!(
        events[0]["result"]["change"]["type"],
        if deposit {
            "deposit"
        } else {
            "placement_payment"
        }
    );
    if !deposit {
        let worker_event = body["lifecycle"]["operation"]["parent_event_id"].clone();
        assert!(worker_event.is_u64());
        assert_eq!(
            events[0]["result"]["change"]["worker_event_id"],
            worker_event
        );
        let placement = body["trace"]
            .as_array()
            .unwrap()
            .iter()
            .find(|event| {
                event["stage"] == "worker_place_before"
                    && event["operation"]["event_id"] == worker_event
            })
            .unwrap();
        equal(
            &events[0]["action_cause"],
            &placement["action_cause"],
            "placement payment lost its action cause",
        );
        assert_eq!(
            events[0]["action_cause"]["action_event_id"],
            body["pending"]["action_event_id"]
        );
        assert_eq!(
            events[0]["action_cause"]["work_turn_event_id"],
            body["pending"]["work_turn_event_id"]
        );
    } else {
        assert_eq!(
            body["lifecycle"]["operation"]["parent_event_id"],
            source["event_id"]
        );
    }
    retry(
        game,
        OWNER,
        &["advance", "--id", &format!("{prefix}-after")],
    );
    let complete = observe(game, OWNER);
    let boundaries: Vec<_> = complete["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"]["event_id"] == event_id)
        .map(|event| event["boundary"].clone())
        .collect();
    assert_eq!(
        boundaries,
        vec![json!("before"), Value::Null, json!("after")]
    );
    paid
}

fn play_and_deposit(game: &mut Game) -> Value {
    turn(game, 1, OWNER, 1);
    assert_eq!(food(&game.observation, OWNER), 4);
    retry(
        game,
        OWNER,
        &[
            "place",
            "--player",
            "0",
            "--worker",
            "1",
            "--space",
            OCCUPATION,
            "--id",
            "bureaucrat-occupation-place",
        ],
    );
    at_stage(game, "action_choice");
    retry(
        game,
        OWNER,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            BUREAUCRAT,
            "--id",
            "bureaucrat-choose",
        ],
    );
    at_stage(game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    assert_eq!(food(&game.observation, OWNER), 4);
    retry(
        game,
        OWNER,
        &["advance", "--id", "bureaucrat-normal-occupation-fee"],
    );
    assert_eq!(food(&game.observation, OWNER), 3);
    at_stage(game, "card_body");
    assert!(!game.owned(BUREAUCRAT));
    retry(game, OWNER, &["advance", "--id", "bureaucrat-card-body"]);
    assert!(game.owned(BUREAUCRAT));
    drive_until(game, "on-play deposit decision", |view| {
        view["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "use_stored_good" && action["action"]["type"] == "deposit"
            })
    });
    let choice = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "use_stored_good" && action["action"]["type"] == "deposit")
        .unwrap()
        .clone();
    let source = choice["source"].clone();
    assert_eq!(source["card"], BUREAUCRAT);
    assert_eq!(source["owner"], OWNER);
    assert_eq!(source["round"], 1);
    assert!(source["event_id"].is_u64());
    let plays: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == BUREAUCRAT)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({"food":1}));
    assert_eq!(plays[0]["operation"]["event_id"], source["event_id"]);
    let expected: Vec<_> = (0..=3)
        .map(|amount| stored_command(&source, "deposit", amount))
        .collect();
    equal(
        &game.observation["legal_actions"],
        &json!(expected),
        "on-play deposit bounds changed",
    );
    assert_eq!(stored(&game.observation), 0);
    for (field, value) in [
        ("owner", json!(VISITOR)),
        ("card", json!("107017")),
        ("round", json!(2)),
        ("event_id", json!(source["event_id"].as_u64().unwrap() + 1)),
    ] {
        let mut command = stored_command(&source, "deposit", 3);
        command["source"][field] = value;
        reject(
            game,
            OWNER,
            &format!("bureaucrat-invalid-source-{field}"),
            command,
        );
    }
    for (label, command) in [
        ("above-three", stored_command(&source, "deposit", 4)),
        ("early-withdrawal", stored_command(&source, "withdraw", 1)),
        (
            "wrong-actor",
            json!({"type":"use_stored_good","player":VISITOR,"source":source,"action":{"type":"deposit","amount":3}}),
        ),
        (
            "negative",
            json!({"type":"use_stored_good","player":OWNER,"source":source,"action":{"type":"deposit","amount":-1}}),
        ),
        (
            "extra-good",
            json!({"type":"use_stored_good","player":OWNER,"source":source,"action":{"type":"deposit","amount":3,"good":"food"}}),
        ),
        (
            "forged-balance",
            json!({"type":"use_stored_good","player":OWNER,"source":source,"action":{"type":"deposit","amount":3},"balance":99}),
        ),
    ] {
        reject(game, OWNER, &format!("bureaucrat-{label}"), command);
    }
    let serialized = source.to_string();
    for (action, amount) in [("deposit", "-1"), ("deposit", "4294967296")] {
        cli_reject(
            game,
            &[
                "stored-good",
                "--player",
                "0",
                "--source",
                &serialized,
                "--action",
                action,
                "--amount",
                amount,
                "--id",
                "bureaucrat-invalid-cli",
            ],
        );
    }
    retry(
        game,
        OWNER,
        &[
            "stored-good",
            "--player",
            "0",
            "--source",
            &serialized,
            "--action",
            "deposit",
            "--amount",
            "3",
            "--id",
            "bureaucrat-deposit",
        ],
    );
    payment_body(game, &source, 3, true, "bureaucrat-deposit");
    drive_until(game, "completed paid occupation and deposit", stable);
    assert_eq!(food(&game.observation, OWNER), 0);
    assert_eq!(stored(&game.observation), 3);
    reject(
        game,
        OWNER,
        "bureaucrat-no-restock",
        stored_command(&source, "deposit", 0),
    );
    source
}

fn withdraw_during_foreign_choice(game: &mut Game, source: &Value) {
    turn(game, 1, CHOOSER, 1);
    retry(
        game,
        CHOOSER,
        &[
            "place",
            "--player",
            "1",
            "--worker",
            "1",
            "--space",
            "starting_player",
            "--id",
            "bureaucrat-foreign-choice-place",
        ],
    );
    at_stage(game, "action_choice");
    let foreign = observe(game, CHOOSER);
    assert_eq!(foreign["pending"]["player"], CHOOSER);
    assert_eq!(foreign["decision_player"], CHOOSER);
    let owner = observe(game, OWNER);
    for card in foreign["cards"]["hand"].as_array().unwrap() {
        assert!(
            !owner.to_string().contains(card.as_str().unwrap()),
            "out-of-turn withdrawal exposed the deciding player's private hand"
        );
    }
    let withdrawals: Vec<_> = owner["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["type"] == "use_stored_good")
        .cloned()
        .collect();
    equal(
        &json!(withdrawals),
        &json!(
            (1..=3)
                .map(|amount| stored_command(source, "withdraw", amount))
                .collect::<Vec<_>>()
        ),
        "out-of-turn withdrawal choices changed",
    );
    for amount in [0, 4] {
        reject(
            game,
            OWNER,
            &format!("bureaucrat-invalid-withdraw-{amount}"),
            stored_command(source, "withdraw", amount),
        );
    }
    let serialized = source.to_string();
    retry(
        game,
        OWNER,
        &[
            "stored-good",
            "--player",
            "0",
            "--source",
            &serialized,
            "--action",
            "withdraw",
            "--amount",
            "1",
            "--id",
            "bureaucrat-withdraw",
        ],
    );
    reject(
        game,
        OWNER,
        "bureaucrat-no-overlapping-withdrawal",
        stored_command(source, "withdraw", 1),
    );
    let subject = observe(game, OWNER)["lifecycle"]["subject"].clone();
    assert_eq!(subject["type"], "immediate_card_receipt");
    assert_eq!(subject["card"], BUREAUCRAT);
    assert_eq!(subject["activation_event_id"], source["event_id"]);
    assert_eq!(
        subject["from"],
        json!({"kind":"card_stock","card":BUREAUCRAT,"activation_event_id":source["event_id"]})
    );
    assert_eq!(subject["goods"], json!({"food":1}));
    retry(
        game,
        OWNER,
        &["advance", "--id", "bureaucrat-withdraw-before"],
    );
    let body = observe(game, OWNER);
    assert!(body["lifecycle"]["boundary"].is_null());
    assert_eq!(body["lifecycle"]["actor"], OWNER);
    assert_eq!(body["lifecycle"]["operation"]["target"], "goods-receive");
    assert_eq!(
        body["lifecycle"]["operation"]["parent_event_id"],
        source["event_id"]
    );
    equal(
        &body["pending"],
        &foreign["pending"],
        "withdrawal replaced the foreign choice",
    );
    assert_eq!(stored(&body), 3);
    assert_eq!(food(&body, OWNER), 0);
    reject(
        game,
        OWNER,
        "bureaucrat-forged-receipt",
        json!({"type":"advance","source":source,"goods":{"food":99}}),
    );
    retry(
        game,
        OWNER,
        &["advance", "--id", "bureaucrat-withdraw-body"],
    );
    let received = observe(game, OWNER);
    assert_eq!(received["lifecycle"]["boundary"], "after");
    assert_eq!(food(&received, OWNER), 1);
    assert_eq!(stored(&received), 2);
    equal(
        &received["pending"],
        &foreign["pending"],
        "withdrawal changed the foreign pending action",
    );
    equal(
        &received["trace"],
        &foreign["trace"],
        "withdrawal fabricated a placement or action",
    );
    let event_id = body["lifecycle"]["operation"]["event_id"].clone();
    let receipts: Vec<_> = received["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"]["event_id"] == event_id && event["boundary"].is_null())
        .collect();
    assert_eq!(receipts.len(), 1);
    equal(
        &receipts[0]["result"],
        &subject,
        "withdrawal did not use the normal card receipt",
    );
    retry(
        game,
        OWNER,
        &["advance", "--id", "bureaucrat-withdraw-after"],
    );
    drive_until(game, "restored foreign minor-improvement choice", |view| {
        view["lifecycle"].is_null() && view["pending"] == foreign["pending"]
    });
    let restored = observe(game, CHOOSER);
    assert_eq!(restored["current_player"], foreign["current_player"]);
    assert_eq!(restored["decision_player"], foreign["decision_player"]);
    equal(
        &restored["legal_actions"],
        &foreign["legal_actions"],
        "withdrawal changed the foreign choices",
    );
    for player in 0..5 {
        equal(
            &restored["players"][player]["workers"],
            &foreign["players"][player]["workers"],
            "withdrawal moved a person",
        );
    }
    retry(
        game,
        CHOOSER,
        &[
            "finish-action",
            "--player",
            "1",
            "--id",
            "bureaucrat-finish-foreign-choice",
        ],
    );
    drive_until(game, "foreign action handoff", stable);
}

fn paid_place(game: &mut Game, source: &Value, target: &str, prefix: &str) {
    let before = observe(game, OWNER);
    let occupants = space(&before, target)["occupants"].as_array().unwrap();
    assert_eq!(occupants.len(), 1);
    let worker = before["players"][OWNER]["workers"]
        .as_array()
        .unwrap()
        .iter()
        .position(Value::is_null)
        .unwrap();
    retry(
        game,
        OWNER,
        &[
            "place",
            "--player",
            "0",
            "--worker",
            &worker.to_string(),
            "--space",
            target,
            "--id",
            &format!("{prefix}-place"),
        ],
    );
    let paid = payment_body(game, source, 1, false, prefix);
    assert!(paid["players"][OWNER]["workers"][worker].is_null());
    at_stage(game, "worker_place_body");
    assert!(game.observation["players"][OWNER]["workers"][worker].is_null());
    assert_eq!(stored(&game.observation), stored(&before) - 1);
    retry(
        game,
        OWNER,
        &["advance", "--id", &format!("{prefix}-person-body")],
    );
    assert_eq!(
        game.observation["players"][OWNER]["workers"][worker],
        target
    );
    assert_eq!(
        space(&game.observation, target)["occupants"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    drive_until(game, "completed paid occupied-space placement", stable);
    assert_eq!(stored(&game.observation), stored(&before) - 1);
}

#[test]
fn bureaucrat_normal_e_cz_paid_deposit_out_of_turn_receipt_foreign_and_own_placement_retry_replay_and_final_undo()
 {
    let started = Instant::now();
    let mut game = Game::new_with_decks(normal_seed(), "e,cz");
    let initial = observe(&mut game, OWNER);
    assert_eq!(initial["decks"], json!(["cz", "e"]));
    assert!(
        initial["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(BUREAUCRAT))
    );
    let private: Vec<_> = initial["cards"]["hand"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card.as_str() != Some(BUREAUCRAT))
        .cloned()
        .collect();
    let foreign_hand = observe(&mut game, VISITOR)["cards"]["hand"].clone();
    retry(
        &mut game,
        OWNER,
        &[
            "place",
            "--player",
            "0",
            "--worker",
            "0",
            "--space",
            "day_laborer",
            "--id",
            "bureaucrat-collect-food-place",
        ],
    );
    drive_until(&mut game, "actual day-laborer Food receipt", stable);
    assert_eq!(food(&game.observation, OWNER), 4);
    let source = play_and_deposit(&mut game);
    withdraw_during_foreign_choice(&mut game, &source);
    assert_replay(&mut game);

    turn(&mut game, 2, OWNER, 0);
    let foreign = observe(&mut game, OWNER);
    assert_eq!(foreign["starting_player"], VISITOR);
    assert_eq!(
        space(&foreign, "starting_player")["occupants"][0]["player"],
        VISITOR
    );
    let empty = space(&foreign, "forest");
    assert_eq!(empty["occupants"].as_array().unwrap().len(), 1);
    assert!(
        empty["accumulation"]
            .as_object()
            .unwrap()
            .values()
            .all(|amount| amount == 0)
    );
    reject(
        &mut game,
        OWNER,
        "bureaucrat-empty-accumulation",
        json!({"type":"place","player":OWNER,"worker":0,"space":"forest"}),
    );
    paid_place(&mut game, &source, "starting_player", "bureaucrat-foreign");
    assert_eq!(game.observation["starting_player"], VISITOR);
    assert_eq!(stored(&game.observation), 1);
    turn(&mut game, 2, OWNER, 1);
    assert_eq!(
        space(&game.observation, "grain_seeds")["occupants"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(game.observation["players"][OWNER]["workers"][1].is_null());
    reject(
        &mut game,
        OWNER,
        "bureaucrat-once-per-round",
        json!({"type":"place","player":OWNER,"worker":1,"space":"grain_seeds"}),
    );
    assert_eq!(stored(&game.observation), 1);
    assert_replay(&mut game);

    turn(&mut game, 3, OWNER, 1);
    let before = observe(&mut game, OWNER);
    assert_eq!(
        space(&before, FIXED_RECEIPT)["occupants"][0]["player"],
        OWNER
    );
    assert!(
        space(&before, FIXED_RECEIPT)["accumulation"]
            .as_object()
            .unwrap()
            .values()
            .all(|amount| amount == 0)
    );
    assert!(
        !space(&before, FIXED_RECEIPT)["immediate"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    let record_before = game.cli_for(OWNER, &["record"]);
    paid_place(
        &mut game,
        &source,
        FIXED_RECEIPT,
        "bureaucrat-own-last-food",
    );
    assert_eq!(stored(&game.observation), 0);
    assert_eq!(food(&game.observation, OWNER), food(&before, OWNER));
    assert_eq!(
        game.observation["players"][OWNER]["workers"],
        json!([FIXED_RECEIPT, FIXED_RECEIPT])
    );
    reject(
        &mut game,
        OWNER,
        "bureaucrat-empty-card-stock",
        stored_command(&source, "withdraw", 1),
    );
    let visitor = observe(&mut game, VISITOR);
    equal(
        &visitor["cards"]["hand"],
        &foreign_hand,
        "the visitor's private hand changed",
    );
    for card in &private {
        assert!(
            !visitor.to_string().contains(card.as_str().unwrap()),
            "foreign observation exposed an unplayed hand identity"
        );
    }
    let record = assert_replay(&mut game);
    for card in &private {
        assert!(
            !record.to_string().contains(card.as_str().unwrap()),
            "public record exposed an unplayed hand identity"
        );
    }
    let decisions = record["commands"].as_array().unwrap();
    assert_eq!(
        decisions
            .iter()
            .filter(|entry| entry["command"]["type"] == "choose_card"
                && entry["command"]["card"] == BUREAUCRAT)
            .count(),
        1
    );
    let storage: Vec<_> = decisions
        .iter()
        .filter(|entry| entry["command"]["type"] == "use_stored_good")
        .map(|entry| entry["command"].clone())
        .collect();
    assert_eq!(storage.len(), 2);
    for command in &storage {
        assert_eq!(command["source_card"], BUREAUCRAT);
        assert!(command.get("source").is_none());
    }
    assert_eq!(storage[0]["action"], json!({"type":"deposit","amount":3}));
    assert_eq!(storage[1]["action"], json!({"type":"withdraw","amount":1}));
    assert!(
        decisions.iter().all(
            |entry| entry["command"]["type"] != "advance" && entry["command"]["type"] != "undo"
        )
    );
    assert!(
        started.elapsed().as_secs() < 1500,
        "bounded Bureaucrat CLI route exceeded its runtime budget"
    );

    // Undo retains allocator gaps; exact public replay comparisons precede the final cancelled placement.
    retry(
        &mut game,
        OWNER,
        &[
            "undo",
            "--player",
            "0",
            "--id",
            "bureaucrat-final-paid-undo",
        ],
    );
    let restored = observe(&mut game, OWNER);
    equal(
        &without_undo_ui(restored),
        &without_undo_ui(before),
        "actual paid-placement Undo changed the original state",
    );
    equal(
        &game.cli_for(OWNER, &["record"]),
        &record_before,
        "Undo retained the paid placement in the public record",
    );
    assert_eq!(stored(&game.observation), 1);
}
