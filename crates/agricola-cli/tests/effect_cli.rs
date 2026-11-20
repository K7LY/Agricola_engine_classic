mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const RESOURCE_SPACES: &[&str] = &[
    "grain_seeds",
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
    "p5_wood_4",
    "p5_clay_3",
];

impl Game {
    fn drive_until(&mut self, plan: &[[&str; 2]], stop: impl Fn(&Value) -> bool) {
        for _ in 0..1800 {
            self.observe_decision();
            if stop(&self.observation) {
                return;
            }
            let actions = self.observation["legal_actions"].as_array().unwrap();
            let command =
                if let Some(advance) = actions.iter().find(|action| action["type"] == "advance") {
                    advance.clone()
                } else if let Some(travel) = actions
                    .iter()
                    .find(|action| action["type"] == "choose_traveling_players")
                {
                    travel.clone()
                } else if let Some(feed) = actions
                    .iter()
                    .filter(|action| action["type"] == "feed")
                    .max_by_key(|action| action["food"].as_u64().unwrap())
                {
                    feed.clone()
                } else {
                    let round = self.observation["round"].as_u64().unwrap() as usize;
                    let desired = plan.get(round - 1).expect("round outside test plan");
                    if self.observation["current_player"] == 0 {
                        actions
                            .iter()
                            .find(|action| {
                                action["type"] == "place"
                                    && action["space"]
                                        == desired[action["worker"].as_u64().unwrap() as usize]
                            })
                            .expect("player zero planned placement is unavailable")
                            .clone()
                    } else {
                        actions
                            .iter()
                            .find(|action| {
                                action["type"] == "place"
                                    && RESOURCE_SPACES.contains(&action["space"].as_str().unwrap())
                                    && !desired.contains(&action["space"].as_str().unwrap())
                            })
                            .expect("filler player has no legal resource space")
                            .clone()
                    }
                };
            self.apply(command);
        }
        panic!("test route did not reach its destination");
    }
}

fn second_turn(observation: &Value, round: u8) -> bool {
    observation["round"] == round
        && observation["current_player"] == 0
        && observation["pending"].is_null()
        && observation["lifecycle"].is_null()
        && !observation["players"][0]["workers"][0].is_null()
        && observation["players"][0]["workers"][1].is_null()
}

fn inventory(observation: &Value, good: &str) -> u64 {
    observation["players"][0]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

impl Game {
    fn reject_unchanged(&mut self, id: &str, command: Value) -> Value {
        let bytes = fs::read(&self.save).unwrap();
        let response = self.request(json!({"id":id,"method":"apply","command":command,"viewer":0}));
        assert_eq!(response["ok"], false, "{response}");
        assert_eq!(fs::read(&self.save).unwrap(), bytes);
        response
    }
}

#[test]
fn well_reservation_choice_is_persistent_validated_and_forward_only_for_bots() {
    let plan = [
        ["p5_reed_stone_wood", "day_laborer"],
        ["p5_reed_stone_wood", "day_laborer"],
        ["p5_reed_stone_wood", "major_or_minor"],
        ["day_laborer", "fishing"],
    ];
    let mut game = Game::new();
    let initial = game.observation.clone();
    let initial_record = game.cli(&["record"]);
    game.place("forest");
    assert!(inventory(&game.observation, "wood") > inventory(&initial, "wood"));
    let discarded_ids: Vec<_> = game.cli(&["record"])["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].clone())
        .collect();
    assert!(!discarded_ids.is_empty());
    let undo_id = game.apply(json!({"type":"undo","player":0}));
    assert_eq!(game.observation["players"], initial["players"]);
    assert_eq!(game.cli(&["record"]), initial_record);
    game.drive_until(&plan, |observation| second_turn(observation, 3));
    game.place("major_or_minor");
    game.choose_card("101010");
    game.settle();
    assert!(game.owned("101010"));
    let food_before = inventory(&game.observation, "food");
    game.drive_until(&plan, |observation| {
        observation["round"] == 4
            && observation["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["type"] == "choose_effect")
    });
    let choice = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_effect")
        .unwrap()
        .clone();
    assert_eq!(choice["player"], 0);
    assert_eq!(choice["key"]["kind"], "reservation");
    assert_eq!(inventory(&game.observation, "food"), food_before);
    let reservation_id = choice["key"]["id"].clone();
    let reservation = game.observation["cards"]["reservations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|reservation| reservation["id"] == reservation_id)
        .unwrap();
    assert_eq!(reservation["source"], "101010");
    assert_eq!(reservation["round"], 4);
    assert_eq!(reservation["status"], "pending");
    assert_eq!(game.observation["timing"]["operation"]["target"], "round");
    assert_eq!(game.observation["timing"]["boundary"], "start");
    assert_eq!(game.observation["timing"]["player"], 0);
    let visible_choice = game.observation["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["key"] == choice["key"])
        .unwrap();
    assert_eq!(visible_choice["source_card"], "101010");
    assert_eq!(
        visible_choice["source_activation_event_id"],
        reservation["cause_event_id"]
    );
    assert_eq!(visible_choice["execution"], "mandatory");
    assert_eq!(visible_choice["effect"]["kind"], "receive");
    assert_eq!(visible_choice["effect"]["goods"]["food"], 1);
    game.restart();
    let wrong_owner = game.reject_unchanged(
        "wrong-effect-owner",
        json!({"type":"choose_effect","player":1,"key":choice["key"]}),
    );
    assert!(
        wrong_owner.to_string().contains("player 0 must act, not 1"),
        "{wrong_owner}"
    );
    let missing_key = game.reject_unchanged(
        "missing-effect-key",
        json!({"type":"choose_effect","player":0,
        "key":{"kind":"reservation","id":u64::MAX}}),
    );
    assert!(
        missing_key
            .to_string()
            .contains("effect was not eligible on entry"),
        "{missing_key}"
    );
    let mandatory = game.reject_unchanged(
        "cannot-skip-well",
        json!({"type":"finish_timing","player":0}),
    );
    assert!(
        mandatory.to_string().contains("MandatoryRemaining"),
        "{mandatory}"
    );
    game.become_bot();
    let key = choice["key"].to_string();
    game.cli_apply_for(
        0,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &key,
            "--id",
            "choose-well-food",
        ],
    );
    game.restart();
    let saved = fs::read(&game.save).unwrap();
    game.apply_id("choose-well-food", choice.clone());
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    let bot_undo = game.reject_unchanged("bot-effect-undo", json!({"type":"undo","player":0}));
    assert!(
        bot_undo.to_string().contains("bot operations cannot undo"),
        "{bot_undo}"
    );
    for _ in 0..48 {
        if inventory(&game.observation, "food") == food_before + 1 {
            break;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        assert!(
            actions.iter().any(|action| action["type"] == "advance"),
            "selected receipt must resolve its children"
        );
        game.advance();
    }
    assert_eq!(inventory(&game.observation, "food"), food_before + 1);
    game.restart();
    let after_receipt = fs::read(&game.save).unwrap();
    game.apply_id("choose-well-food", choice);
    assert_eq!(fs::read(&game.save).unwrap(), after_receipt);
    assert_eq!(inventory(&game.observation, "food"), food_before + 1);
    for _ in 0..64 {
        if game.observation["phase"] == "work" && game.observation["lifecycle"].is_null() {
            break;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        if actions.iter().any(|action| action["type"] == "advance") {
            game.advance();
        } else if let Some(finish) = actions
            .iter()
            .find(|action| action["type"] == "finish_timing")
        {
            game.apply(finish.clone());
        } else {
            panic!("receipt timing failed to finish: {actions:?}");
        }
    }
    assert_eq!(game.observation["phase"], "work");
    assert_eq!(game.observation["round"], 4);
    assert_eq!(inventory(&game.observation, "food"), food_before + 1);
    assert!(game.observation["undo_available_for"].is_null());
    let receipts: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "card_receipt"
                && event["result"]["source_card"] == "101010"
                && event["round"] == 4
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    let final_reservation = game.observation["cards"]["reservations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|reservation| reservation["id"] == reservation_id)
        .unwrap();
    assert_eq!(final_reservation["status"], "completed");
    game.restart();
    let record = game.cli(&["record"]);
    assert!(!record.to_string().contains("\"undo\""));
    for command in record["commands"].as_array().unwrap() {
        assert!(command.get("allocator_start").is_none());
        assert_ne!(command["command"]["type"], "advance");
        assert_ne!(command["command"]["type"], "undo");
        assert!(!discarded_ids.contains(&command["id"]));
        assert_ne!(command["id"], undo_id);
    }
    let selected = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["command"]["type"] == "choose_effect")
        .expect("completed reservation choice remains in the record");
    assert_eq!(
        selected["command"]["effect"],
        json!({
            "kind":"scheduled_receive",
            "source_card":"101010",
            "source_schedule_ordinal":1,
            "target_round":4
        })
    );
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn raft_receive_option_cli_restarts_records_and_replays_the_selected_bundle() {
    let plan = [["forest", "starting_player"], ["fishing", "day_laborer"]];
    let mut game = Game::new_with_seed(12);
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!("101022"))
    );
    game.place("forest");
    game.drive_until(&plan, |observation| second_turn(observation, 1));
    game.place("starting_player");
    game.choose_card("101022");
    game.settle();
    game.drive_until(&plan, |observation| {
        observation["round"] == 2
            && observation["current_player"] == 0
            && observation["pending"].is_null()
            && observation["lifecycle"].is_null()
            && observation["players"][0]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .all(Value::is_null)
    });

    let reed_before = inventory(&game.observation, "reed");
    game.place("fishing");
    let choices: Vec<_> = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["type"] == "choose_effect_option")
        .cloned()
        .collect();
    assert_eq!(choices.len(), 2);
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["type"] != "choose_effect")
    );
    let reed = choices
        .iter()
        .find(|choice| choice["option"]["goods"]["reed"] == 1)
        .unwrap();
    let key = serde_json::to_string(&reed["key"]).unwrap();
    let option = serde_json::to_string(&reed["option"]).unwrap();
    game.cli_apply_for(
        0,
        &[
            "choose-effect-option",
            "--player",
            "0",
            "--key",
            &key,
            "--option",
            &option,
            "--id",
            "raft-reed-cli",
        ],
    );
    game.restart();
    game.settle();
    assert_eq!(inventory(&game.observation, "reed"), reed_before + 1);

    let record = game.cli(&["record"]);
    let decision = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["command"]["type"] == "choose_effect_option")
        .unwrap();
    assert_eq!(
        decision["command"]["effect"],
        json!({"kind":"ability","source_card":"101022","ability_index":0})
    );
    assert_eq!(decision["command"]["option"]["goods"]["reed"], 1);
    assert!(decision["command"].get("key").is_none());
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
}
