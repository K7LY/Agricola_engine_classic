#[allow(dead_code)]
mod support;

use agricola_core::Game as CoreGame;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use std::process::Command;
use support::{Game, canonical_replay_observation};

const SEERESS: &str = "107006";

fn normal_deal() -> Game {
    let seed = (0..1024)
        .find(|&seed| {
            CoreGame::with_decks(seed, 0, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap()
                .hands[0]
                .contains(&CardId::Seeress)
        })
        .expect("a bounded normal E/Cz deal provides Seeress to the starting player");
    let game = Game::new_with_decks(seed, "e,cz");
    assert_eq!(game.observation["decks"], json!(["cz", "e"]));
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(SEERESS))
    );
    game
}

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..180 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = ["advance", "finish_timing", "finish_action"]
            .iter()
            .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
            .unwrap_or_else(|| {
                panic!(
                    "Seeress route stopped: pending={}, lifecycle={}, timing={}",
                    game.observation["pending"],
                    game.observation["lifecycle"],
                    game.observation["timing"]
                )
            })
            .clone();
        game.apply(command);
    }
    panic!("Seeress play exceeded its continuation bound");
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, |view| {
        view["pending"]["next_stage"] == stage
            && view["lifecycle"].is_null()
            && view["timing"].is_null()
    });
}

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][0]["inventory"][good].as_u64().unwrap_or(0)
}

fn retry(game: &mut Game, args: &[&str]) {
    game.cli_apply_for(0, args);
    let accepted = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, args);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        accepted,
        "retry changed the save"
    );
    game.restart();
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before = game.observation.clone();
    let response = game.request(json!({
        "id":id, "method":"apply", "viewer":0, "command":command
    }));
    assert_eq!(response["ok"], false, "{id} was unexpectedly accepted");
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "{id} changed the save"
    );
    game.restart();
    assert_eq!(
        game.observation, before,
        "{id} changed the live observation"
    );
}

fn assert_private_names_absent(public: &Value, schedule: &Value) {
    fn private_value<'a>(
        value: &'a Value,
        spaces: &[&str],
        pointer: &str,
    ) -> Option<(String, &'a str)> {
        match value {
            Value::String(space) if spaces.contains(&space.as_str()) => {
                Some((pointer.to_owned(), space))
            }
            Value::Array(values) => values.iter().enumerate().find_map(|(index, value)| {
                private_value(value, spaces, &format!("{pointer}/{index}"))
            }),
            Value::Object(fields) => fields.iter().find_map(|(key, value)| {
                let key = key.replace('~', "~0").replace('/', "~1");
                private_value(value, spaces, &format!("{pointer}/{key}"))
            }),
            _ => None,
        }
    }

    let spaces: Vec<_> = schedule
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["space"].as_str().unwrap())
        .collect();
    // Farm and inventory object keys also name fences and animals; only values
    // can identify an unrevealed action space on these observation surfaces.
    if let Some((pointer, space)) = private_value(public, &spaces, "") {
        panic!("unrevealed round-card space {space:?} leaked at JSON pointer {pointer}");
    }
}

fn assert_owner_only(game: &mut Game, expected: &Value) {
    let saved = fs::read(&game.save).unwrap();
    let owner_bot = game.cli_for(0, &["--bot", "show"]);
    assert_eq!(owner_bot["private_rounds"], *expected);
    for viewer in 1..5 {
        let human = game.request(json!({
            "id":format!("seeress-foreign-{viewer}"), "method":"observe", "player":viewer
        }));
        assert_eq!(human["ok"], true);
        let bot = game.cli_for(viewer, &["--bot", "show"]);
        for view in [&human["result"], &bot] {
            assert!(view["private_rounds"].is_null());
            assert!(
                view["legal_actions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|action| {
                        action["type"] != "inspect_future_rounds"
                            && action["type"] != "reorder_future_rounds"
                    })
            );
            assert_private_names_absent(view, &expected["schedule"]);
        }
    }
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "read-only views changed the save"
    );
}

fn assert_replay(game: &mut Game) {
    let saved = fs::read(&game.save).unwrap();
    let live = canonical_replay_observation(game.cli_for(0, &["show"]));
    let replay = canonical_replay_observation(game.cli_for(0, &["replay"])["observation"].clone());
    assert_eq!(
        replay, live,
        "Seeress public replay changed the owner observation"
    );
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "read-only replay changed the save"
    );
}

#[test]
fn seeress_normal_e_cz_deal_pays_receives_then_privately_orders_once_and_replays() {
    let mut game = normal_deal();
    let initial_food = stock(&game.observation, "food");
    let initial_stone = stock(&game.observation, "stone");
    let inspect = json!({"type":"inspect_future_rounds", "player":0, "source_card":SEERESS});
    reject(&mut game, "seeress-unplayed-inspection", inspect.clone());

    let saved = fs::read(&game.save).unwrap();
    let missing_source = Command::new(env!("CARGO_BIN_EXE_agricola"))
        .arg("--save")
        .arg(&game.save)
        .args([
            "inspect-future-rounds",
            "--player",
            "0",
            "--id",
            "missing-source",
        ])
        .output()
        .unwrap();
    assert!(!missing_source.status.success());
    assert!(String::from_utf8_lossy(&missing_source.stderr).contains("--source-card"));
    assert_eq!(fs::read(&game.save).unwrap(), saved);

    game.place("p5_occupation_or_family_growth");
    retry(
        &mut game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            SEERESS,
            "--id",
            "seeress-choice",
        ],
    );
    at_stage(&mut game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    assert_eq!(stock(&game.observation, "food"), initial_food);
    assert!(!game.owned(SEERESS));
    assert!(game.observation["private_rounds"].is_null());
    retry(&mut game, &["advance", "--id", "seeress-fee-body"]);
    assert_eq!(stock(&game.observation, "food"), initial_food - 1);
    at_stage(&mut game, "card_body");
    assert!(!game.owned(SEERESS));
    assert_eq!(stock(&game.observation, "stone"), initial_stone);
    retry(&mut game, &["advance", "--id", "seeress-card-body"]);
    assert!(game.owned(SEERESS));
    assert_eq!(stock(&game.observation, "stone"), initial_stone);
    let plays: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == SEERESS)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({"food":1}));
    let activation = plays[0]["operation"]["event_id"].clone();
    reject(&mut game, "seeress-before-private-body", inspect.clone());

    drive_until(&mut game, |view| {
        view["lifecycle"]["subject"]["type"] == "immediate_card_receipt"
            && view["lifecycle"]["subject"]["card"] == SEERESS
            && view["lifecycle"]["boundary"].is_null()
    });
    let receipt = game.observation["lifecycle"].clone();
    assert_eq!(receipt["actor"], 0);
    assert_eq!(receipt["operation"]["target"], "goods-receive");
    assert_eq!(receipt["operation"]["parent_event_id"], activation);
    assert_eq!(receipt["subject"]["activation_event_id"], activation);
    assert_eq!(receipt["subject"]["from"], json!({"kind":"general_stock"}));
    assert_eq!(receipt["subject"]["goods"], json!({"stone":1}));
    assert_eq!(stock(&game.observation, "stone"), initial_stone);
    assert!(game.observation["private_rounds"].is_null());
    retry(&mut game, &["advance", "--id", "seeress-stone-body"]);
    assert_eq!(stock(&game.observation, "stone"), initial_stone + 1);

    drive_until(&mut game, |view| {
        view["lifecycle"]["operation"]["target"] == "private-round-inspect"
            && view["lifecycle"]["boundary"].is_null()
            && view["lifecycle"]["requires_choice"] == false
    });
    let inspection = game.observation["lifecycle"].clone();
    assert_eq!(inspection["operation"]["parent_event_id"], activation);
    assert_eq!(game.observation["undo_available_for"], 0);
    assert!(game.observation["private_rounds"].is_null());
    let received: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "immediate_card_receipt"
                && event["result"]["card"] == SEERESS
        })
        .collect();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0]["operation"], receipt["operation"]);
    assert_eq!(received[0]["result"]["goods"], json!({"stone":1}));
    retry(&mut game, &["advance", "--id", "seeress-inspection-body"]);
    assert!(game.observation["undo_available_for"].is_null());
    let expected = game.observation["private_rounds"].clone();
    assert_eq!(
        expected["source"],
        json!({"kind":"physical","source":{"card":SEERESS,"owner":0,"activation_event_id":activation}})
    );
    assert_eq!(expected["round"], 1);
    assert_eq!(expected["access"], "first_three_order");
    let schedule = expected["schedule"].as_array().unwrap();
    assert_eq!(schedule.len(), 3);
    assert_eq!(
        schedule
            .iter()
            .map(|card| card["round"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![2, 3, 4]
    );
    assert_eq!(game.observation["decision_player"], 0);
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["type"] == "reorder_future_rounds")
    );
    let reveals: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["result"]["type"] == "private_round_inspection")
        .collect();
    assert_eq!(reveals.len(), 1);
    assert_eq!(reveals[0]["operation"], inspection["operation"]);
    assert_eq!(reveals[0]["result"]["source"], expected["source"]);
    assert_eq!(reveals[0]["result"]["count"], 3);
    assert_owner_only(&mut game, &expected);
    reject(
        &mut game,
        "seeress-mandatory-order-cannot-inspect",
        inspect.clone(),
    );
    reject(
        &mut game,
        "seeress-mandatory-order-cannot-advance",
        json!({"type":"advance"}),
    );
    reject(
        &mut game,
        "seeress-private-undo",
        json!({"type":"undo", "player":0}),
    );

    let order = json!({"expected":expected, "positions":[4,3,2]});
    let command = json!({"type":"reorder_future_rounds", "player":0, "order":order});
    for (label, forged) in [
        ("owner", json!(1)),
        ("card", json!("103327")),
        (
            "activation_event_id",
            json!(activation.as_u64().unwrap() + 1),
        ),
    ] {
        let mut invalid = command.clone();
        invalid["order"]["expected"]["source"]["source"][label] = forged;
        reject(&mut game, &format!("seeress-forged-{label}"), invalid);
    }
    for access in ["stage_order", "top_card"] {
        let mut invalid = command.clone();
        invalid["order"]["expected"]["access"] = json!(access);
        reject(&mut game, &format!("seeress-forged-{access}"), invalid);
    }
    let mut invalid = command.clone();
    invalid["player"] = json!(1);
    reject(&mut game, "seeress-foreign-order", invalid);
    let mut invalid = command.clone();
    invalid["order"]["expected"]["schedule"][0]["space"] = json!("invented");
    reject(&mut game, "seeress-forged-schedule", invalid);
    let mut invalid = command.clone();
    invalid["order"]["expected"]["round"] = json!(2);
    reject(&mut game, "seeress-forged-round", invalid);
    for positions in [json!([2, 2, 4]), json!([2, 3]), json!([2, 3, 5])] {
        let mut invalid = command.clone();
        invalid["order"]["positions"] = positions;
        reject(&mut game, "seeress-invalid-permutation", invalid);
    }
    let serialized = order.to_string();
    retry(
        &mut game,
        &[
            "reorder-future-rounds",
            "--player",
            "0",
            "--order",
            &serialized,
            "--id",
            "seeress-order",
        ],
    );
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let decisions: Vec<_> = save["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "reorder_future_rounds")
        .collect();
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0]["command"], command);
    let top = game.cli_for(0, &["show"])["private_rounds"].clone();
    assert_eq!(top["access"], "top_card");
    assert_eq!(
        top["schedule"],
        json!([{"round":2,"space":schedule[2]["space"]}])
    );
    reject(&mut game, "seeress-three-card-order-consumed", command);
    drive_until(&mut game, settled);
    retry(
        &mut game,
        &[
            "inspect-future-rounds",
            "--source-card",
            SEERESS,
            "--player",
            "0",
            "--id",
            "seeress-top-inspection",
        ],
    );
    let owner = game.cli_for(0, &["show"]);
    assert_eq!(owner["private_rounds"], top);
    assert_eq!(stock(&owner, "food"), initial_food - 1);
    assert_eq!(stock(&owner, "stone"), initial_stone + 1);
    assert!(
        owner["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["type"] != "reorder_future_rounds")
    );
    reject(
        &mut game,
        "seeress-top-cannot-reorder",
        json!({"type":"reorder_future_rounds", "player":0, "order":{"expected":top,"positions":[2]}}),
    );
    reject(
        &mut game,
        "seeress-foreign-inspection",
        json!({"type":"inspect_future_rounds", "player":1,"source_card":SEERESS}),
    );
    reject(
        &mut game,
        "seeress-wrong-inspection-source",
        json!({"type":"inspect_future_rounds", "player":0,"source_card":"103327"}),
    );
    assert_owner_only(&mut game, &owner["private_rounds"]);
    let record = game.cli(&["record"]);
    let commands = record["commands"].as_array().unwrap();
    let permutations: Vec<_> = commands
        .iter()
        .filter(|entry| entry["command"]["type"] == "reorder_future_rounds")
        .collect();
    assert_eq!(permutations.len(), 1);
    assert_eq!(permutations[0]["command"]["source_card"], SEERESS);
    assert_eq!(permutations[0]["command"]["positions"], order["positions"]);
    assert!(permutations[0]["command"]["progress"].is_object());
    assert!(permutations[0]["command"].get("expected").is_none());
    assert!(permutations[0]["command"].get("order").is_none());
    let inspections: Vec<_> = commands
        .iter()
        .filter(|entry| entry["command"]["type"] == "inspect_future_rounds")
        .collect();
    assert_eq!(inspections.len(), 1);
    assert_eq!(inspections[0]["command"]["source_card"], SEERESS);
    assert!(inspections[0]["command"]["progress"].is_object());
    for kind in ["inspect_future_rounds", "reorder_future_rounds"] {
        let mut missing_source = record.clone();
        missing_source["commands"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|entry| entry["command"]["type"] == kind)
            .unwrap()["command"]
            .as_object_mut()
            .unwrap()
            .remove("source_card");
        assert!(serde_json::from_value::<agricola_core::GameRecord>(missing_source).is_err());
    }
    let public =
        json!({"record":record,"trace":owner["trace"],"lifecycle_trace":owner["lifecycle_trace"]});
    assert_private_names_absent(&public, &expected["schedule"]);
    assert!(!public.to_string().contains("first_three_order"));
    assert_replay(&mut game);
    game.restart();
}
