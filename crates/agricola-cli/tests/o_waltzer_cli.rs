#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use support::{Game, canonical_replay_observation};

const WALTZER: &str = "105010";
const FILLER: &[&str] = &[
    "reed_bank",
    "fishing",
    "grain_seeds",
    "day_laborer",
    "p5_wood_4",
    "p5_clay_3",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn stable(view: &Value) -> bool {
    view["phase"] == "work" && view["pending"].is_null() && view["lifecycle"].is_null()
}

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..1200 {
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
                "Waltzer route stopped in round {}: pending={}, lifecycle={}",
                game.observation["round"],
                game.observation["pending"],
                game.observation["lifecycle"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Waltzer continuation exceeded its bound");
}

fn owner_turn(game: &mut Game, round: u8) {
    drive_until(game, |view| {
        view["round"] == round && view["current_player"] == 0 && stable(view)
    });
}

fn observe(game: &mut Game, player: usize) -> Value {
    let response = game.request(json!({"id":"waltzer-observe","method":"observe","player":player}));
    assert_eq!(response["ok"], true, "{response}");
    response["result"].clone()
}

fn layouts(view: &Value) -> Vec<Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "board_action_layout"
        })
        .map(|event| event["result"].clone())
        .collect()
}

fn retry_cli(game: &mut Game, args: &[&str]) {
    game.cli_apply_for(0, args);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, args);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "retry rewrote the save"
    );
    game.restart();
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let before = fs::read(&game.save).unwrap();
    let response = game.request(json!({"id":id,"method":"apply","command":command,"viewer":0}));
    assert_eq!(response["ok"], false, "{response}");
    assert!(
        fs::read(&game.save).unwrap() == before,
        "rejection rewrote the save"
    );
    game.restart();
}

fn assert_replay(game: &mut Game) {
    let actual = canonical_replay_observation(game.observation.clone());
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    for field in [
        "round",
        "phase",
        "current_player",
        "players",
        "worker_availability",
        "spaces",
        "cards",
        "pending",
        "trace",
        "lifecycle_trace",
    ] {
        assert!(
            replay[field] == actual[field],
            "public replay changed {field}"
        );
    }
}

fn place_cli(game: &mut Game, worker: &str, space: &str, id: &str) {
    retry_cli(
        game,
        &[
            "place", "--player", "0", "--worker", worker, "--space", space, "--id", id,
        ],
    );
}

#[test]
fn waltzer_actual_e_o_play_layout_two_family_turns_retry_undo_decline_and_public_replay() {
    let mut game = Game::new_with_decks_and_starting_player(0, "e,o", 0);
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(WALTZER))
    );
    assert!(layouts(&game.observation).is_empty());
    owner_turn(&mut game, 1);
    let food = game.observation["players"][0]["inventory"]["food"].clone();
    game.place("occupation");
    game.choose_card(WALTZER);
    drive_until(&mut game, |view| {
        view["lifecycle"]["operation"]["target"] == "card-random-draw"
    });
    assert!(layouts(&game.observation).is_empty());
    assert_eq!(game.observation["undo_available_for"], 0);
    assert!(game.observation["undo_barrier_warning"].is_string());
    game.restart();
    retry_cli(&mut game, &["advance", "--id", "waltzer-draw-layout"]);
    assert!(game.observation["undo_available_for"].is_null());
    reject(
        &mut game,
        "waltzer-after-draw-undo",
        json!({"type":"undo","player":0}),
    );
    let layout = layouts(&game.observation);
    assert_eq!(layout.len(), 1);
    let green = layout[0]["green_actions"].as_array().unwrap();
    assert_eq!(green.len(), 6);
    let actual: BTreeSet<_> = green.iter().map(|id| id.as_str().unwrap()).collect();
    let expected: BTreeSet<_> = [
        "p5_reed_stone_wood",
        "p5_take_animals",
        "p5_build_room_or_traveling_players",
        "p5_occupation_or_family_growth",
        "p5_wood_4",
        "p5_clay_3",
    ]
    .into_iter()
    .collect();
    assert_eq!(actual, expected);
    drive_until(&mut game, stable);
    let played = observe(&mut game, 0);
    assert_eq!(played["players"][0]["inventory"]["food"], food);
    let plays: Vec<_> = played["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == WALTZER)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({}));
    assert_eq!(
        layout[0]["source"],
        json!({"card":WALTZER,"owner":0,"event_id":plays[0]["operation"]["event_id"],"round":1})
    );
    assert_eq!(layouts(&observe(&mut game, 1)), layout);
    assert_replay(&mut game);

    owner_turn(&mut game, 1);
    game.place("starting_player");
    drive_until(&mut game, stable);
    owner_turn(&mut game, 2);
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    place_cli(&mut game, "0", "forest", "waltzer-first");
    drive_until(&mut game, |view| view["pending"]["next_stage"] == "handoff");
    let first_turn = game.observation["pending"]["work_turn_event_id"].clone();
    let first_action = game.observation["pending"]["action_event_id"].clone();
    let second = json!({"type":"place","player":0,"worker":1,"space":"clay_pit"});
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .contains(&second)
    );
    for space in ["reed_bank", "grain_seeds", "day_laborer"] {
        reject(
            &mut game,
            &format!("waltzer-unrelated-{space}"),
            json!({"type":"place","player":0,"worker":1,"space":space}),
        );
    }
    reject(
        &mut game,
        "waltzer-wrong-owner",
        json!({"type":"place","player":1,"worker":1,"space":"clay_pit"}),
    );
    place_cli(&mut game, "1", "clay_pit", "waltzer-second");
    let second_turn = game.observation["pending"]["work_turn_event_id"].clone();
    assert_ne!(second_turn, first_turn);
    assert_ne!(game.observation["pending"]["action_event_id"], first_action);
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(
        saved["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["id"] == "waltzer-second")
            .count(),
        1
    );
    drive_until(&mut game, |view| view["pending"]["next_stage"] == "handoff");
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["type"] != "place")
    );
    drive_until(&mut game, stable);
    assert_eq!(game.observation["current_player"], 1);
    let completed = observe(&mut game, 0);
    assert_eq!(
        completed["players"][0]["workers"],
        json!(["forest", "clay_pit"])
    );
    for (good, space) in [("wood", "forest"), ("clay", "clay_pit")] {
        let amount = before["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == space)
            .unwrap()["accumulation"][good]
            .as_u64()
            .unwrap();
        assert_eq!(
            completed["players"][0]["inventory"][good]
                .as_u64()
                .unwrap_or(0),
            before["players"][0]["inventory"][good]
                .as_u64()
                .unwrap_or(0)
                + amount
        );
    }
    let actions: Vec<_> = completed["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == 0
                && event["stage"] == "action_use_end"
                && (event["work_turn"]["event_id"] == first_turn
                    || event["work_turn"]["event_id"] == second_turn)
        })
        .collect();
    assert_eq!(actions.len(), 2);
    for (action, (space, worker, good)) in actions
        .iter()
        .zip([("forest", 0, "wood"), ("clay_pit", 1, "clay")])
    {
        assert_eq!(action["space"], space);
        assert_eq!(action["work_turn"]["target"], "work-turn");
        assert_eq!(
            action["action_use"]["placement"]["worker"],
            json!({"kind":"family","index":worker})
        );
        assert_eq!(
            action["action_use"]["taken"][good],
            action["action_use"]["received"][good]
        );
        assert!(action["action_use"]["received"][good].as_u64().unwrap() > 0);
        assert!(action["action_use"]["card_space_visit"].is_null());
    }
    assert_eq!(layouts(&completed), layout);
    let record = game.cli(&["record"]);
    let pair: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "place"
                && entry["command"]["player"] == 0
                && ["forest", "clay_pit"].contains(&entry["command"]["space"].as_str().unwrap())
        })
        .collect();
    assert_eq!(pair.len(), 2);
    assert_eq!(pair[1]["command"], second);
    assert_replay(&mut game);

    retry_cli(
        &mut game,
        &["undo", "--player", "0", "--id", "waltzer-pair-undo"],
    );
    let restored = observe(&mut game, 0);
    for field in [
        "players",
        "spaces",
        "cards",
        "trace",
        "lifecycle_trace",
        "current_player",
    ] {
        assert!(
            restored[field] == before[field],
            "pair Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == before_record,
        "pair Undo left a public decision"
    );
    assert_eq!(layouts(&restored), layout);
    assert_replay(&mut game);
    place_cli(&mut game, "0", "forest", "waltzer-decline-first");
    drive_until(&mut game, |view| view["pending"]["next_stage"] == "handoff");
    retry_cli(&mut game, &["advance", "--id", "waltzer-decline-second"]);
    drive_until(&mut game, stable);
    assert_eq!(game.observation["current_player"], 1);
    assert_eq!(
        game.observation["players"][0]["workers"],
        json!(["forest", null])
    );
    assert_eq!(layouts(&game.observation), layout);
    assert_replay(&mut game);
}
