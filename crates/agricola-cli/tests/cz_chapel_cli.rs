#[allow(dead_code)]
mod support;

use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use std::process::Command;
use support::Game;

const CHAPEL: &str = "107017";
const SPACE: &str = "chapel";
const OWNER: usize = 0;
const VISITOR: usize = 1;
const FILLER: &[&str] = &[
    "grain_seeds",
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_wood_4",
    "p5_clay_3",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn normal_seed() -> u64 {
    (0..2048)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap()
                .hands[OWNER]
                .contains(&CardId::Chapel)
        })
        .expect("a bounded normal E/Cz deal gives Chapel to its owner")
}

fn stable(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn stored(view: &Value) -> u64 {
    view["cards"]["stored_goods"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["source"]["card"] == CHAPEL)
        .map(|entry| entry["goods"]["stone"].as_u64().unwrap())
        .sum()
}

fn space(view: &Value) -> &Value {
    view["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == SPACE)
        .unwrap()
}

fn summary(view: &Value) -> Value {
    json!({
        "round":view["round"], "phase":view["phase"],
        "current":view["current_player"], "decision":view["decision_player"],
        "stage":view["pending"]["next_stage"],
        "lifecycle":{"target":view["lifecycle"]["operation"]["target"],
            "boundary":view["lifecycle"]["boundary"],
            "subject":view["lifecycle"]["subject"]["type"]},
        "actions":view["legal_actions"].as_array().unwrap().iter()
            .map(|action| action["type"].clone()).collect::<Vec<_>>()
    })
}

fn reserved(round: u64, id: &str) -> bool {
    match round {
        1 => ["p5_clay_3", "p5_reed_stone_wood"].contains(&id),
        2 => ["p5_reed_stone_wood", "starting_player"].contains(&id),
        3 | 4 => id == "p5_reed_stone_wood",
        5..=8 => [SPACE, "p5_reed_stone_wood"].contains(&id),
        _ => id == SPACE,
    }
}

fn planned_space(view: &Value) -> Option<&'static str> {
    let round = view["round"].as_u64()?;
    let player = view["current_player"].as_u64()? as usize;
    let worker = view["players"][player]["workers"]
        .as_array()?
        .iter()
        .position(Value::is_null)?;
    match (round, player, worker) {
        (1, OWNER, 0) => Some("p5_clay_3"),
        (1, OWNER, 1) | (2, OWNER, 0) => Some("p5_reed_stone_wood"),
        (2, OWNER, 1) => Some("starting_player"),
        (3 | 4, VISITOR, 0) => Some("p5_reed_stone_wood"),
        _ => None,
    }
}

fn drive_until(game: &mut Game, goal: &str, stop: impl Fn(&Value) -> bool) {
    let mut recent = Vec::new();
    for _ in 0..6000 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        recent.push(summary(&game.observation));
        if recent.len() > 5 {
            recent.remove(0);
        }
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
            actions
                .iter()
                .find(|action| action["type"] == "feed" && action["food"] == 0)
        })
        .or_else(|| {
            let round = game.observation["round"].as_u64()?;
            if let Some(planned) = planned_space(&game.observation) {
                actions
                    .iter()
                    .find(|action| action["type"] == "place" && action["space"] == planned)
            } else {
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && action["space"]
                            .as_str()
                            .is_some_and(|id| FILLER.contains(&id) && !reserved(round, id))
                })
            }
        })
        .unwrap_or_else(|| panic!("Chapel route stopped before {goal}: {}", json!(recent)))
        .clone();
        game.apply(command);
    }
    panic!(
        "Chapel exceeded its bounded route to {goal}: {}",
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
                .filter(|location| !location.is_null())
                .count()
                == worker
    });
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn observe(game: &mut Game, viewer: usize) -> Value {
    let response = game.request(json!({"id":"chapel-observe","method":"observe","player":viewer}));
    assert_eq!(response["ok"], true);
    response["result"].clone()
}

fn retry(game: &mut Game, viewer: usize, args: &[&str]) -> Value {
    let first = game.cli_for(viewer, args);
    let saved = fs::read(&game.save).unwrap();
    let id = args.windows(2).find(|pair| pair[0] == "--id").unwrap()[1];
    let durable: Value = serde_json::from_slice(&saved).unwrap();
    let command = durable["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == id)
        .unwrap()["command"]
        .clone();
    let request = json!({"id":id,"method":"apply","viewer":viewer,"command":command});
    let repeated = game.request(request.clone());
    assert_eq!(repeated["ok"], true);
    assert!(repeated["result"] == first, "resend changed its response");
    game.apply_id(id, command);
    game.restart();
    let restarted = game.request(request);
    assert_eq!(restarted["ok"], true);
    assert!(
        restarted["result"] == first,
        "restart resend changed its response"
    );
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "restart resend changed the save"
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
    assert!(
        observe(game, viewer) == before,
        "{id} changed the observation"
    );
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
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
            _ => paths.push(path.to_string()),
        }
    }
    let mut paths = Vec::new();
    walk(left, right, "", &mut paths);
    paths
}

fn assert_replay(game: &mut Game, viewer: usize) {
    let saved = fs::read(&game.save).unwrap();
    let live = observe(game, viewer);
    let replay = game.cli_for(viewer, &["replay"]);
    let expected = without_undo_ui(live);
    let actual = without_undo_ui(replay["observation"].clone());
    assert!(
        actual == expected,
        "public replay changed viewer {viewer}'s observation at {:?}",
        differing_paths(&actual, &expected)
    );
    assert!(
        replay["record"] == game.cli_for(viewer, &["record"]),
        "replay changed the record"
    );
    let path = game.save.with_file_name("chapel-public-record.json");
    fs::write(&path, serde_json::to_vec(&replay["record"]).unwrap()).unwrap();
    assert!(
        game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]) == replay,
        "external replay changed viewer {viewer}'s result"
    );
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "read-only replay changed the save"
    );
}

fn assert_undo(game: &mut Game, player: usize, before: &Value, record: &Value, id: &str) {
    retry(
        game,
        player,
        &["undo", "--player", &player.to_string(), "--id", id],
    );
    let restored = observe(game, player);
    for field in [
        "players",
        "worker_availability",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "pending",
        "lifecycle",
        "timing",
        "current_player",
        "feeding",
        "outcome",
    ] {
        assert!(
            restored[field] == before[field],
            "actual Chapel Undo changed {field}"
        );
    }
    assert!(
        game.cli_for(player, &["record"]) == *record,
        "Undo retained Chapel decisions"
    );
}

fn play_chapel(game: &mut Game, prefix: &str) -> Value {
    let before = observe(game, OWNER);
    assert_eq!(stock(&before, OWNER, "clay"), 3);
    assert_eq!(stock(&before, OWNER, "stone"), 2);
    game.place("starting_player");
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "choose_card"
                    && action["card"] == CHAPEL
                    && action["cost"] == json!({"kind":"resources"})
            })
    );
    reject(
        game,
        OWNER,
        &format!("{prefix}-wrong-card-actor"),
        json!({"type":"choose_card","player":VISITOR,"card":CHAPEL,"cost":{"kind":"resources"}}),
    );
    retry(
        game,
        OWNER,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            CHAPEL,
            "--id",
            &format!("{prefix}-choose"),
        ],
    );
    at_stage(game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"clay":2})
    );
    assert_eq!(stock(&game.observation, OWNER, "clay"), 3);
    assert!(
        !game.observation["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .any(|space| space["id"] == SPACE)
    );
    retry(game, OWNER, &["advance", "--id", &format!("{prefix}-clay")]);
    assert_eq!(stock(&game.observation, OWNER, "clay"), 1);
    at_stage(game, "card_body");
    assert!(!game.owned(CHAPEL));
    retry(game, OWNER, &["advance", "--id", &format!("{prefix}-body")]);
    assert!(game.owned(CHAPEL));
    let source = space(&game.observation)["source"]["source"].clone();
    assert_eq!(source["card"], CHAPEL);
    assert_eq!(source["owner"], OWNER);
    assert!(source["activation_event_id"].is_u64());
    assert_eq!(stored(&game.observation), 0);
    assert_eq!(space(&game.observation)["occupants"], json!([]));
    let body: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == CHAPEL)
        .collect();
    assert_eq!(body.len(), 1);
    assert_eq!(body[0]["card"]["payment"], json!({"clay":2}));
    assert_eq!(
        body[0]["operation"]["event_id"],
        source["activation_event_id"]
    );
    drive_until(game, "completed normal Chapel play", stable);
    source
}

fn visit(game: &mut Game, player: usize, amount: u8, source: &Value, prefix: &str) {
    let before = observe(game, player);
    let stone_before = stock(&before, player, "stone");
    let begging_before = before["players"][player]["begging"].as_u64().unwrap();
    let stored_before = stored(&before);
    let worker = before["players"][player]["workers"]
        .as_array()
        .unwrap()
        .iter()
        .position(Value::is_null)
        .unwrap();
    retry(
        game,
        player,
        &[
            "place",
            "--player",
            &player.to_string(),
            "--worker",
            &worker.to_string(),
            "--space",
            SPACE,
            "--id",
            &format!("{prefix}-place"),
        ],
    );
    at_stage(game, "worker_place_body");
    assert!(game.observation["players"][player]["workers"][worker].is_null());
    retry(
        game,
        player,
        &["advance", "--id", &format!("{prefix}-person")],
    );
    assert_eq!(
        game.observation["players"][player]["workers"][worker],
        SPACE
    );
    assert_eq!(
        space(&game.observation)["occupants"],
        json!([{"player":player,"worker":{"kind":"family","index":worker}}])
    );
    at_stage(game, "action_choice");
    let chosen = observe(game, player);
    let maximum = stone_before.min(begging_before).min(2);
    let expected: Vec<_> = (0..=maximum).map(|amount| {
        json!({"type":"choose_card_action_space","player":player,"choice":{"return_begging":{"amount":amount}}})
    }).collect();
    assert_eq!(chosen["legal_actions"], json!(expected));
    assert_eq!(chosen["pending"]["player"], player);
    assert_eq!(chosen["pending"]["space"], SPACE);
    assert_eq!(stored(&chosen), stored_before);
    for (label, command) in [
        (
            "wrong-actor",
            json!({"type":"choose_card_action_space","player":(player+1)%5,"choice":{"return_begging":{"amount":amount}}}),
        ),
        (
            "above-two",
            json!({"type":"choose_card_action_space","player":player,"choice":{"return_begging":{"amount":3}}}),
        ),
        (
            "goods-choice",
            json!({"type":"choose_card_action_space","player":player,"choice":"goods"}),
        ),
        (
            "forged-source",
            json!({"type":"choose_card_action_space","player":player,"choice":{"return_begging":{"amount":amount}},"source":source}),
        ),
        (
            "forged-storage",
            json!({"type":"choose_card_action_space","player":player,"choice":{"return_begging":{"amount":amount,"stones":99}}}),
        ),
    ] {
        reject(game, player, &format!("{prefix}-{label}"), command);
    }
    if maximum < 2 {
        reject(
            game,
            player,
            &format!("{prefix}-unaffordable"),
            json!({"type":"choose_card_action_space","player":player,"choice":{"return_begging":{"amount":maximum+1}}}),
        );
    }
    retry(
        game,
        player,
        &[
            "choose-card-action-space",
            "--player",
            &player.to_string(),
            "--choice",
            "return_begging",
            "--amount",
            &amount.to_string(),
            "--id",
            &format!("{prefix}-choose"),
        ],
    );
    let goods = if amount == 0 {
        json!({})
    } else {
        json!({"stone":amount})
    };
    let subject =
        json!({"type":"card_storage_payment","source":source,"player":player,"goods":goods});
    assert_eq!(game.observation["lifecycle"]["subject"], subject);
    assert_eq!(game.observation["lifecycle"]["boundary"], "before");
    assert_eq!(game.observation["lifecycle"]["actor"], player);
    assert_eq!(
        game.observation["lifecycle"]["operation"]["target"],
        "goods-pay"
    );
    assert_eq!(
        game.observation["lifecycle"]["operation"]["parent_event_id"],
        chosen["pending"]["action_event_id"]
    );
    assert_eq!(stored(&game.observation), stored_before);
    retry(
        game,
        player,
        &["advance", "--id", &format!("{prefix}-before")],
    );
    let body = observe(game, player);
    assert!(body["lifecycle"]["boundary"].is_null());
    assert_eq!(body["lifecycle"]["subject"], subject);
    assert_eq!(body["pending"]["player"], player);
    assert_eq!(body["lifecycle"]["actor"], player);
    assert_eq!(stock(&body, player, "stone"), stone_before);
    assert_eq!(body["players"][player]["begging"], begging_before);
    assert_eq!(stored(&body), stored_before);
    for (field, value) in [
        ("player", json!((player + 1) % 5)),
        ("source", source.clone()),
        ("stones", json!(99)),
        ("amount", json!(amount)),
    ] {
        let mut command = json!({"type":"advance"});
        command[field] = value;
        reject(
            game,
            player,
            &format!("{prefix}-forged-body-{field}"),
            command,
        );
    }
    retry(
        game,
        player,
        &["advance", "--id", &format!("{prefix}-storage-body")],
    );
    let paid = observe(game, player);
    assert_eq!(paid["lifecycle"]["boundary"], "after");
    assert_eq!(paid["lifecycle"]["subject"], subject);
    assert_eq!(
        stock(&paid, player, "stone"),
        stone_before - u64::from(amount)
    );
    assert_eq!(
        paid["players"][player]["begging"],
        begging_before - u64::from(amount)
    );
    assert_eq!(stored(&paid), stored_before + u64::from(amount));
    assert_eq!(paid["pending"]["player"], player);
    assert_eq!(
        paid["pending"]["action_event_id"],
        chosen["pending"]["action_event_id"]
    );
    assert_eq!(
        paid["pending"]["work_turn_event_id"],
        chosen["pending"]["work_turn_event_id"]
    );
    assert!(
        paid["trace"] == body["trace"],
        "storage created a work turn or action use"
    );
    for other in 0..5 {
        if other != player {
            assert!(
                paid["players"][other] == body["players"][other],
                "Chapel payment changed player {other}'s stock"
            );
        }
    }
    if stored_before + u64::from(amount) > 0 {
        assert_eq!(
            paid["cards"]["stored_goods"],
            json!([{"source":source,"goods":{"stone":stored_before+u64::from(amount)}}])
        );
    } else {
        assert_eq!(paid["cards"]["stored_goods"], json!([]));
    }
    let event_id = body["lifecycle"]["operation"]["event_id"].clone();
    let receipts: Vec<_> = paid["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"]["event_id"] == event_id && event["boundary"].is_null())
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["subject"], subject);
    assert_eq!(
        receipts[0]["result"],
        json!({"type":"chapel_exchange","source":source,"player":player,"stones":amount})
    );
    assert_eq!(receipts[0]["actor"], player);
    let action = chosen["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["stage"] == "action_use_before"
                && event["operation"]["event_id"] == chosen["pending"]["action_event_id"]
        })
        .unwrap();
    assert_eq!(receipts[0]["action_cause"], action["action_cause"]);
    assert_eq!(receipts[0]["action_cause"]["player"], player);
    retry(
        game,
        player,
        &["advance", "--id", &format!("{prefix}-after")],
    );
    at_stage(game, "action_use_body");
    assert_eq!(stored(&game.observation), stored_before + u64::from(amount));
    retry(
        game,
        player,
        &["advance", "--id", &format!("{prefix}-action-body")],
    );
    at_stage(game, "handoff");
    retry(
        game,
        player,
        &["advance", "--id", &format!("{prefix}-handoff")],
    );
    assert!(stable(&game.observation));
    let complete = observe(game, player);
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
    assert_eq!(stored(&complete), stored_before + u64::from(amount));
    assert_eq!(
        space(&complete)["occupants"],
        json!([{"player":player,"worker":{"kind":"family","index":worker}}])
    );
    reject(
        game,
        player,
        &format!("{prefix}-second-choice"),
        json!({"type":"choose_card_action_space","player":player,"choice":{"return_begging":{"amount":amount}}}),
    );
}

#[test]
fn chapel_normal_e_cz_clay_play_real_begging_owner_and_visitor_storage_undo_retry_and_public_replay()
 {
    let mut game = Game::new_with_decks(normal_seed(), "e,cz");
    let initial = observe(&mut game, OWNER);
    assert_eq!(initial["decks"], json!(["cz", "e"]));
    assert!(
        initial["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(CHAPEL))
    );
    let private: Vec<_> = initial["cards"]["hand"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card.as_str() != Some(CHAPEL))
        .cloned()
        .collect();
    let foreign_hand = observe(&mut game, VISITOR)["cards"]["hand"].clone();
    turn(&mut game, 2, OWNER, 1);
    let source = play_chapel(&mut game, "chapel-play");
    assert_replay(&mut game, OWNER);
    assert_replay(&mut game, VISITOR);

    turn(&mut game, 3, VISITOR, 1);
    assert_eq!(game.observation["players"][VISITOR]["begging"], 0);
    assert_eq!(stock(&game.observation, VISITOR, "stone"), 1);
    visit(&mut game, VISITOR, 0, &source, "chapel-no-begging-zero");
    assert_eq!(stored(&game.observation), 0);

    turn(&mut game, 5, OWNER, 0);
    let hungry = observe(&mut game, OWNER);
    for player in [OWNER, VISITOR] {
        assert_eq!(hungry["players"][player]["begging"], 4);
        assert_eq!(stock(&hungry, player, "stone"), 2);
        let feeding: Vec<_> = hungry["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| {
                event["actor"] == player
                    && event["round"] == 4
                    && event["boundary"].is_null()
                    && event["result"]["type"] == "feeding"
            })
            .collect();
        assert_eq!(feeding.len(), 1);
        assert_eq!(
            feeding[0]["result"],
            json!({"type":"feeding","required":4,"paid":0,"begging":4})
        );
    }
    visit(&mut game, OWNER, 0, &source, "chapel-zero");
    assert_eq!(stored(&game.observation), 0);
    assert_replay(&mut game, OWNER);
    assert_replay(&mut game, VISITOR);

    turn(&mut game, 6, OWNER, 0);
    visit(&mut game, OWNER, 1, &source, "chapel-owner");
    assert_eq!(stock(&game.observation, OWNER, "stone"), 1);
    assert_replay(&mut game, OWNER);

    turn(&mut game, 7, VISITOR, 0);
    let before_foreign = observe(&mut game, VISITOR);
    let foreign_record = game.cli_for(VISITOR, &["record"]);
    visit(&mut game, VISITOR, 2, &source, "chapel-visitor");
    assert_eq!(
        stock(&game.observation, OWNER, "stone"),
        stock(&before_foreign, OWNER, "stone")
    );
    assert_eq!(stored(&game.observation), 3);
    assert_eq!(stock(&game.observation, VISITOR, "stone"), 0);
    let observer = observe(&mut game, VISITOR);
    assert!(
        observer["cards"]["hand"] == foreign_hand,
        "foreign hand changed"
    );
    for card in private {
        assert!(
            !observer.to_string().contains(card.as_str().unwrap()),
            "foreign observation exposed an unplayed hand identity"
        );
    }

    let record = game.cli_for(OWNER, &["record"]);
    let commands = record["commands"].as_array().unwrap();
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry["command"]["type"] == "choose_card"
                && entry["command"]["card"] == CHAPEL)
            .count(),
        1
    );
    let exchanges: Vec<_> = commands
        .iter()
        .filter(|entry| entry["command"]["type"] == "choose_card_action_space")
        .map(|entry| entry["command"].clone())
        .collect();
    assert_eq!(
        exchanges,
        vec![
            json!({"type":"choose_card_action_space","player":VISITOR,"choice":{"return_begging":{"amount":0}}}),
            json!({"type":"choose_card_action_space","player":OWNER,"choice":{"return_begging":{"amount":0}}}),
            json!({"type":"choose_card_action_space","player":OWNER,"choice":{"return_begging":{"amount":1}}}),
            json!({"type":"choose_card_action_space","player":VISITOR,"choice":{"return_begging":{"amount":2}}}),
        ]
    );
    assert!(
        !commands
            .iter()
            .any(|entry| entry["command"]["type"] == "advance"
                || entry["command"]["type"] == "undo"
                || entry["command"].to_string().contains("event_id"))
    );
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(
        save["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["id"] == "chapel-visitor-storage-body")
            .count(),
        1
    );
    game.restart();
    assert_replay(&mut game, OWNER);
    assert_replay(&mut game, VISITOR);
    // Undo keeps allocator gaps that public records intentionally regenerate.
    // Exact replay checks therefore precede this final cancelled attempt.
    assert_undo(
        &mut game,
        VISITOR,
        &before_foreign,
        &foreign_record,
        "chapel-undo-visitor-storage",
    );
    assert_eq!(stored(&game.observation), 1);
}

#[test]
fn chapel_cli_invalid_amount_and_reward_syntax_never_writes_a_save() {
    let mut game = Game::new_with_decks(normal_seed(), "e,cz");
    let saved = fs::read(&game.save).unwrap();
    for (choice, amount) in [
        ("return_begging", None),
        ("return_begging", Some("3")),
        ("return_begging", Some("-1")),
        ("goods", Some("1")),
        ("bonus_points", Some("0")),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_agricola"));
        command.arg("--save").arg(&game.save).args([
            "choose-card-action-space",
            "--player",
            "0",
            "--choice",
            choice,
            "--id",
            "chapel-invalid-cli-syntax",
        ]);
        if let Some(amount) = amount {
            command.args(["--amount", amount]);
        }
        assert!(
            !command.output().unwrap().status.success(),
            "invalid Chapel CLI syntax was accepted"
        );
        assert!(
            fs::read(&game.save).unwrap() == saved,
            "invalid CLI syntax changed the save"
        );
    }
    game.restart();
}
