#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const PRODIGY: &str = "105012";
const LOVER: &str = "101291";
const PLAN: [[&str; 2]; 3] = [
    ["forest", "occupation"],
    ["day_laborer", "fishing"],
    ["day_laborer", "occupation"],
];
const FILLER_SPACES: &[&str] = &[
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
            "choose_effect",
            "finish_action",
            "choose_traveling_players",
        ]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .or_else(|| {
            let round = game.observation["round"].as_u64().unwrap() as usize;
            let reserved = PLAN.get(round - 1).expect("growth route left its rounds");
            actions.iter().find(|action| {
                action["type"] == "place"
                    && action["player"] != 0
                    && FILLER_SPACES.contains(&action["space"].as_str().unwrap())
                    && !reserved.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "growth route stopped: round={}, player={}, pending={}, lifecycle={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["lifecycle"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("growth route exceeded its continuation bound");
}

fn turn(game: &mut Game, round: u8, worker: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
            && view["players"][0]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|space| !space.is_null())
                .count()
                == worker
    });
}

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][0]["inventory"][good].as_u64().unwrap_or(0)
}

fn conversion_bodies(view: &Value) -> Vec<&Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == 0
                && event["boundary"].is_null()
                && event["result"]["type"] == "ability_conversion"
                && event["result"]["source"]["source"]["source"]["card"] == PRODIGY
        })
        .collect()
}

fn points(view: &Value) -> u64 {
    conversion_bodies(view)
        .iter()
        .map(|event| event["result"]["bonus_points"].as_u64().unwrap())
        .sum()
}

fn activation(view: &Value, card: &str, payment: Value) -> Value {
    let plays: Vec<_> = view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == card)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], payment);
    plays[0]["operation"]["event_id"].clone()
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Child Prodigy public replay changed the observation"
    );
}

fn play_lover(game: &mut Game, prodigy_activation: &Value) -> Value {
    game.place("occupation");
    game.choose_card(LOVER);
    drive_until(game, |view| {
        view["timing"]["choices"].as_array().is_some_and(|choices| {
            choices
                .iter()
                .any(|choice| choice["source_card"] == PRODIGY)
        })
    });
    assert!(game.owned(LOVER));
    let lover_activation = activation(&game.observation, LOVER, json!({"food":5}));
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(stock(&game.observation, "wood"), 3);
    assert_eq!(points(&game.observation), 0);
    let growth: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["actor"] == 0 && event["stage"] == "family_grow_body")
        .collect();
    assert_eq!(growth.len(), 1);
    assert_eq!(
        growth[0]["family"],
        json!({
            "reed_hut_admission":null,
            "before_count":2,
            "after_count":3,
            "newborn_workers":[2],
            "origin":{"kind":"card_effect","source":LOVER},
            "requires_room":false
        })
    );
    let timing = &game.observation["timing"];
    assert_eq!(timing["operation"], growth[0]["operation"]);
    assert_eq!(timing["operation"]["target"], "family-growth");
    assert_eq!(timing["boundary"], "after");
    assert_eq!(timing["player"], 0);
    let grant_id = &game.observation["pending"]["action_event_id"];
    assert!(grant_id.is_u64());
    assert_ne!(*grant_id, lover_activation);
    assert_eq!(timing["operation"]["parent_event_id"], *grant_id);
    assert_ne!(timing["operation"]["event_id"], *grant_id);
    let choice = timing["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == PRODIGY)
        .unwrap()
        .clone();
    assert_eq!(choice["source_activation_event_id"], *prodigy_activation);
    assert_eq!(choice["key"]["kind"], "ability");
    assert_eq!(choice["key"]["instance_id"], *prodigy_activation);
    assert_eq!(choice["key"]["ability_index"], 0);
    assert_eq!(choice["execution"], "optional");
    assert_eq!(
        choice["effect"],
        json!({"kind":"pay_for_points","good":"wood","cost_per_point":1,"maximum":2})
    );
    let options: Vec<_> = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["type"] == "choose_effect_option")
        .map(|action| {
            assert_eq!(action["key"], choice["key"]);
            action["option"].clone()
        })
        .collect();
    assert_eq!(
        options,
        vec![
            json!({"kind":"pay_then_receive","cost":{"wood":1},"goods":{}}),
            json!({"kind":"pay_then_receive","cost":{"wood":2},"goods":{}}),
        ]
    );
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| { action["type"] == "finish_timing" && action["player"] == 0 })
    );
    choice
}

fn pay(game: &mut Game, choice: &Value, amount: u64, suffix: &str) {
    let key = choice["key"].to_string();
    let option = json!({"kind":"pay_then_receive","cost":{"wood":amount},"goods":{}}).to_string();
    let choose_id = format!("prodigy-cli-choose-{suffix}");
    let choose = [
        "choose-effect-option",
        "--player",
        "0",
        "--key",
        &key,
        "--option",
        &option,
        "--id",
        &choose_id,
    ];
    game.restart();
    game.cli_apply_for(0, &choose);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &choose);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "option retry changed the save"
    );
    assert_eq!(stock(&game.observation, "wood"), 3);
    assert_eq!(points(&game.observation), 0);
    game.restart();
    drive_until(game, |view| {
        view["lifecycle"]["subject"]["type"] == "ability_conversion"
            && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == PRODIGY
            && view["lifecycle"]["boundary"].is_null()
            && view["lifecycle"]["requires_choice"] == false
    });
    assert_eq!(stock(&game.observation, "wood"), 3);
    assert_eq!(points(&game.observation), 0);
    let operation = game.observation["lifecycle"]["operation"].clone();
    let source = game.observation["lifecycle"]["subject"]["source"].clone();
    assert_eq!(operation["target"], "goods-convert");
    assert_eq!(operation["parent_event_id"], source["trigger_event_id"]);
    assert_eq!(source["key"], choice["key"]);
    assert_eq!(
        source["source"]["source"]["activation_event_id"],
        choice["source_activation_event_id"]
    );
    let growth = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "family_grow_body")
        .unwrap();
    assert_eq!(source["trigger_event_id"], growth["operation"]["event_id"]);
    assert_eq!(
        game.observation["lifecycle"]["subject"]["input"],
        json!({"wood":amount})
    );
    assert_eq!(
        game.observation["lifecycle"]["subject"]["output"],
        json!({})
    );
    game.restart();
    let body_id = format!("prodigy-cli-body-{suffix}");
    let body = ["advance", "--id", &body_id];
    game.cli_apply_for(0, &body);
    assert_eq!(stock(&game.observation, "wood"), 3 - amount);
    assert_eq!(points(&game.observation), amount);
    let paid = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &body);
    assert!(
        fs::read(&game.save).unwrap() == paid,
        "Body retry changed the save"
    );
    game.restart();
    game.settle();
    let bodies = conversion_bodies(&game.observation);
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["operation"], operation);
    assert_eq!(bodies[0]["result"]["source"], source);
    assert_eq!(bodies[0]["result"]["input"], json!({"wood":amount}));
    assert_eq!(bodies[0]["result"]["output"], json!({}));
    assert_eq!(bodies[0]["result"]["bonus_points"], amount);
    let events: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"] == operation)
        .collect();
    let before = events
        .iter()
        .position(|event| event["boundary"] == "before")
        .unwrap();
    let body = events
        .iter()
        .position(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "ability_conversion"
        })
        .unwrap();
    let after = events
        .iter()
        .position(|event| event["boundary"] == "after")
        .unwrap();
    assert!(before < body && body < after);
    let record = game.cli(&["record"]);
    let selected: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "choose_effect_option")
        .collect();
    assert_eq!(selected.len(), 1);
    assert_eq!(
        selected[0]["command"]["effect"],
        json!({
            "kind":"ability","source_card":PRODIGY,"ability_index":0
        })
    );
    assert_eq!(
        selected[0]["command"]["option"],
        json!({
            "kind":"pay_then_receive","cost":{"wood":amount},"goods":{}
        })
    );
    assert!(selected[0]["command"].get("key").is_none());
    game.restart();
    assert_replay(game);
}

fn undo(game: &mut Game, before: &Value, record: &Value, id: &str) {
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", id]);
    for field in ["players", "cards", "spaces", "trace", "lifecycle_trace"] {
        assert!(
            game.observation[field] == before[field],
            "Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == *record,
        "Undo changed the public record"
    );
    assert_eq!(stock(&game.observation, "wood"), 3);
    assert_eq!(points(&game.observation), 0);
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    game.restart();
    assert_replay(game);
}

#[test]
fn child_prodigy_normal_k_o_deal_charges_occupation_fee_then_pays_wood_after_lover_growth() {
    let mut game = Game::new_with_decks(76, "k,o");
    let owner = game.request(json!({"id":"prodigy-owner-hand","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    assert_eq!(owner["result"]["decks"], json!(["k", "o"]));
    for card in [PRODIGY, LOVER] {
        assert!(
            owner["result"]["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    turn(&mut game, 1, 0);
    game.place("forest");
    turn(&mut game, 1, 1);
    let food_before = stock(&game.observation, "food");
    game.place("occupation");
    game.choose_card(PRODIGY);
    game.settle();
    assert!(game.owned(PRODIGY));
    assert_eq!(stock(&game.observation, "food"), food_before);
    assert_eq!(stock(&game.observation, "wood"), 3);
    assert_eq!(points(&game.observation), 0);
    let prodigy_activation = activation(&game.observation, PRODIGY, json!({}));
    for (round, worker, space) in [
        (2, 0, "day_laborer"),
        (2, 1, "fishing"),
        (3, 0, "day_laborer"),
    ] {
        turn(&mut game, round, worker);
        game.place(space);
    }
    turn(&mut game, 3, 1);
    let before = game.observation.clone();
    let record = game.cli(&["record"]);
    let choice = play_lover(&mut game, &prodigy_activation);
    for amount in [0, 3] {
        let saved = fs::read(&game.save).unwrap();
        let rejected = game.request(json!({
            "id":format!("prodigy-cli-invalid-{amount}"),
            "method":"apply", "viewer":0,
            "command":{"type":"choose_effect_option","player":0,"key":choice["key"],
                "option":{"kind":"pay_then_receive","cost":{"wood":amount},"goods":{}}}
        }));
        assert_eq!(rejected["ok"], false);
        assert!(
            fs::read(&game.save).unwrap() == saved,
            "invalid payment changed the save"
        );
    }
    pay(&mut game, &choice, 2, "two");
    undo(&mut game, &before, &record, "prodigy-cli-undo-two");
    let choice = play_lover(&mut game, &prodigy_activation);
    pay(&mut game, &choice, 1, "one");
    undo(&mut game, &before, &record, "prodigy-cli-undo-one");
    play_lover(&mut game, &prodigy_activation);
    game.cli_apply_for(
        0,
        &[
            "finish-timing",
            "--player",
            "0",
            "--id",
            "prodigy-cli-decline",
        ],
    );
    game.settle();
    assert_eq!(stock(&game.observation, "wood"), 3);
    assert_eq!(points(&game.observation), 0);
    assert!(conversion_bodies(&game.observation).is_empty());
    game.restart();
    assert_replay(&mut game);
}
