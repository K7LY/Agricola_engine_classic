#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const BACKER: &str = "105001";
const ARTIST: &str = "105002";
const THEATER: &str = "p5_build_room_or_traveling_players";
const FILLER: &[&str] = &[
    "grain_seeds",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_reed_stone_wood",
    "p5_wood_4",
    "p5_clay_3",
];

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..500 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = ["advance", "finish_timing", "finish_action"]
            .iter()
            .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
            .or_else(|| {
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && action["player"] != 0
                        && FILLER.contains(&action["space"].as_str().unwrap())
                })
            })
            .unwrap_or_else(|| {
                panic!(
                    "animal exchange route stopped: round={}, player={}, pending={}, lifecycle={}",
                    game.observation["round"],
                    game.observation["decision_player"],
                    game.observation["pending"],
                    game.observation["lifecycle"]
                )
            })
            .clone();
        game.apply(command);
    }
    panic!("animal exchange route exceeded its continuation bound");
}

fn turn(game: &mut Game, round: u8, player: usize, worker: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == player
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
            && view["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|space| !space.is_null())
                .count()
                == worker
    });
}

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn choice(view: &Value, card: &str) -> Option<Value> {
    view["timing"]["choices"]
        .as_array()?
        .iter()
        .find(|choice| choice["source_card"] == card)
        .cloned()
}

fn body(view: &Value, kind: &str, card: &str) -> bool {
    view["lifecycle"]["subject"]["type"] == kind
        && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == card
        && view["lifecycle"]["boundary"].is_null()
        && view["lifecycle"]["requires_choice"] == false
}

fn body_events<'a>(view: &'a Value, kind: &str, card: &str) -> Vec<&'a Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == kind
                && event["result"]["source"]["source"]["source"]["card"] == card
        })
        .collect()
}

fn activation(view: &Value, card: &str, payment: Value) -> Value {
    let play = view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == card)
        .unwrap();
    assert_eq!(play["card"]["payment"], payment);
    play["operation"]["event_id"].clone()
}

fn retry_cli(game: &mut Game, player: usize, command: &[&str]) {
    game.cli_apply_for(player, command);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(player, command);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "retry changed the accepted save"
    );
    game.restart();
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "animal exchange public replay changed state"
    );
}

fn assert_undo(game: &mut Game, player: usize, before: &Value, record: &Value, id: &str) {
    game.cli_apply_for(
        player,
        &["undo", "--player", &player.to_string(), "--id", id],
    );
    for field in [
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "pending",
        "lifecycle",
        "timing",
        "housing",
    ] {
        assert!(
            game.observation[field] == before[field],
            "Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == *record,
        "Undo changed the prior record"
    );
    game.restart();
    assert_replay(game);
}

#[test]
fn normal_e_o_deal_purchases_received_sheep_then_converts_it_after_actual_traveling_players() {
    let mut game = Game::new_with_decks(1064, "e,o");
    let owner = game.request(json!({"id":"exchange-owner-hand","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    assert_eq!(owner["result"]["decks"], json!(["e", "o"]));
    for card in [BACKER, ARTIST] {
        assert!(
            owner["result"]["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    assert!(
        game.observation["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .any(|space| space["id"] == "sheep")
    );
    let initial_food = stock(&game.observation, 0, "food");
    game.place("occupation");
    game.choose_card(BACKER);
    game.settle();
    let backer_activation = activation(&game.observation, BACKER, json!({}));
    assert_eq!(stock(&game.observation, 0, "food"), initial_food);
    turn(&mut game, 1, 0, 1);
    game.place("day_laborer");
    turn(&mut game, 2, 0, 0);
    game.place("occupation");
    game.choose_card(ARTIST);
    game.settle();
    let artist_activation = activation(&game.observation, ARTIST, json!({"food":1}));
    turn(&mut game, 2, 1, 0);
    let before_take = game.observation.clone();
    let before_take_record = game.cli(&["record"]);
    game.place("sheep");
    drive_until(&mut game, |view| choice(view, BACKER).is_some());
    assert_eq!(stock(&game.observation, 1, "sheep"), 2);
    assert_undo(
        &mut game,
        1,
        &before_take,
        &before_take_record,
        "exchange-before-foreign-choice",
    );
    game.place("sheep");
    drive_until(&mut game, |view| choice(view, BACKER).is_some());
    let buy_choice = choice(&game.observation, BACKER).unwrap();
    assert_eq!(buy_choice["source_activation_event_id"], backer_activation);
    assert_eq!(buy_choice["execution"], "optional");
    assert_eq!(
        buy_choice["effect"],
        json!({"kind":"buy_received_animal","seller":1,"animals":["sheep"]})
    );
    let original_receipt = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["stage"] == "goods_receive_body"
                && event["actor"] == 1
                && event["space"] == "sheep"
        })
        .unwrap()
        .clone();
    assert_eq!(original_receipt["goods"][0]["goods"], json!({"sheep":2}));
    assert_eq!(
        original_receipt["goods"][0]["from"],
        json!({"kind":"action_space","space":"sheep"})
    );
    let buyer_food = stock(&game.observation, 0, "food");
    let seller_food = stock(&game.observation, 1, "food");
    let key = buy_choice["key"].to_string();
    let option = json!({"kind":"buy_received_animal","animal":"sheep"}).to_string();
    game.restart();
    retry_cli(
        &mut game,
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
            "exchange-buy",
        ],
    );
    drive_until(&mut game, |view| {
        body(view, "animal_receipt_purchase", BACKER)
    });
    assert_eq!(stock(&game.observation, 0, "food"), buyer_food);
    assert_eq!(stock(&game.observation, 1, "food"), seller_food);
    assert_eq!(stock(&game.observation, 1, "sheep"), 2);
    let transfer = game.observation["lifecycle"]["operation"].clone();
    let purchase_source = game.observation["lifecycle"]["subject"]["source"].clone();
    assert_eq!(transfer["target"], "goods-transfer");
    assert_eq!(
        transfer["parent_event_id"],
        purchase_source["trigger_event_id"]
    );
    assert_eq!(
        purchase_source["source"]["source"]["activation_event_id"],
        backer_activation
    );
    assert_eq!(
        purchase_source["trigger_event_id"],
        original_receipt["operation"]["event_id"]
    );
    assert_eq!(purchase_source["key"], buy_choice["key"]);
    assert_eq!(
        game.observation["lifecycle"]["subject"]["purchase"],
        json!({"seller":1,"animal":"sheep","food":2})
    );
    retry_cli(&mut game, 0, &["advance", "--id", "exchange-transfer-body"]);
    assert_eq!(stock(&game.observation, 0, "food"), buyer_food - 2);
    assert_eq!(stock(&game.observation, 0, "sheep"), 0);
    assert_eq!(stock(&game.observation, 1, "food"), seller_food + 2);
    assert_eq!(stock(&game.observation, 1, "sheep"), 1);
    let mut housed = vec![];
    for _ in 0..2 {
        drive_until(&mut game, |view| {
            view["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["type"] == "choose_housing")
        });
        let player = game.observation["housing"]["player"].as_u64().unwrap() as usize;
        assert_eq!(stock(&game.observation, player, "sheep"), 1);
        game.apply(json!({"type":"choose_housing","player":player,"plan":{"placements":[{"pen":{"type":"house"},"animal":"sheep","count":1}],"released":{}}}));
        housed.push(player);
    }
    housed.sort();
    assert_eq!(housed, vec![0, 1]);
    drive_until(&mut game, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    let transfers = body_events(&game.observation, "animal_receipt_purchase", BACKER);
    assert_eq!(transfers.len(), 1);
    assert_eq!(transfers[0]["operation"], transfer);
    assert_eq!(transfers[0]["result"]["source"], purchase_source);
    let receipts = body_events(&game.observation, "ability_receipt", BACKER);
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["actor"], 0);
    assert_eq!(
        receipts[0]["result"]["from"],
        json!({"kind":"player_stock","player":1})
    );
    assert_eq!(receipts[0]["result"]["goods"], json!({"sheep":1}));
    assert_eq!(receipts[0]["result"]["source"], purchase_source);
    assert_ne!(
        receipts[0]["result"]["bundle_id"],
        original_receipt["goods"][0]["bundle_id"]
    );
    let trace = game.observation["lifecycle_trace"].as_array().unwrap();
    let transfer_position = trace
        .iter()
        .position(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "animal_receipt_purchase"
        })
        .unwrap();
    let receipt_position = trace
        .iter()
        .position(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "ability_receipt"
                && event["result"]["source"]["source"]["source"]["card"] == BACKER
        })
        .unwrap();
    let housing_position = trace
        .iter()
        .position(|event| {
            event["boundary"].is_null()
                && event["actor"] == 0
                && event["result"]["type"] == "housing"
        })
        .unwrap();
    assert!(transfer_position < receipt_position && receipt_position < housing_position);
    assert_eq!(
        game.observation["trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["stage"] == "goods_take_body"
                && event["actor"] == 1
                && event["space"] == "sheep")
            .count(),
        1
    );
    for player in [0, 1] {
        assert_eq!(stock(&game.observation, player, "sheep"), 1);
        assert_eq!(
            game.observation["players"][player]["housing_pending"],
            false
        );
    }
    let saved = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({"id":"exchange-foreign-undo","method":"apply","viewer":1,"command":{"type":"undo","player":1}}));
    assert_eq!(rejected["ok"], false);
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "foreign Undo crossed the choice barrier"
    );
    let record = game.cli(&["record"]);
    let bought = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["command"]["type"] == "choose_effect_option")
        .unwrap();
    assert_eq!(
        bought["command"]["effect"],
        json!({"kind":"ability","source_card":BACKER,"ability_index":0})
    );
    assert_eq!(
        bought["command"]["option"],
        json!({"kind":"buy_received_animal","animal":"sheep"})
    );
    assert!(bought["command"].get("key").is_none());
    game.restart();
    assert_replay(&mut game);

    turn(&mut game, 2, 0, 1);
    let before_theater = game.observation.clone();
    let before_theater_record = game.cli(&["record"]);
    assert_eq!(
        game.observation["cards"]["owned"][0],
        json!([BACKER, ARTIST])
    );
    let food_before_theater = stock(&game.observation, 0, "food");
    game.place(THEATER);
    assert!(choice(&game.observation, ARTIST).is_none());
    game.apply(json!({"type":"choose_traveling_players","player":0}));
    drive_until(&mut game, |view| choice(view, ARTIST).is_some());
    let artist_choice = choice(&game.observation, ARTIST).unwrap();
    assert_eq!(
        artist_choice["source_activation_event_id"],
        artist_activation
    );
    assert_eq!(
        artist_choice["effect"],
        json!({"kind":"convert","input":{"sheep":1},"output":{"food":4},"bonus_points":0})
    );
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "finish_timing" && action["player"] == 0)
    );
    let theater_food = stock(&game.observation, 0, "food");
    assert!(theater_food > food_before_theater);
    let artist_key = artist_choice["key"].to_string();
    retry_cli(
        &mut game,
        0,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &artist_key,
            "--id",
            "exchange-artist",
        ],
    );
    drive_until(&mut game, |view| body(view, "ability_conversion", ARTIST));
    assert_eq!(stock(&game.observation, 0, "sheep"), 1);
    assert_eq!(stock(&game.observation, 0, "food"), theater_food);
    let conversion = game.observation["lifecycle"]["operation"].clone();
    let conversion_source = game.observation["lifecycle"]["subject"]["source"].clone();
    assert_eq!(conversion["target"], "goods-convert");
    assert_eq!(
        conversion["parent_event_id"],
        conversion_source["trigger_event_id"]
    );
    assert_eq!(
        conversion_source["source"]["source"]["activation_event_id"],
        artist_activation
    );
    assert_eq!(conversion_source["key"], artist_choice["key"]);
    let theater = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["stage"] == "action_use_after" && event["actor"] == 0 && event["space"] == THEATER
        })
        .unwrap();
    assert_eq!(
        theater["action_use"]["completed_branches"],
        json!(["traveling_players"])
    );
    assert_eq!(
        conversion_source["trigger_event_id"],
        theater["operation"]["event_id"]
    );
    retry_cli(&mut game, 0, &["advance", "--id", "exchange-artist-body"]);
    assert_eq!(stock(&game.observation, 0, "sheep"), 0);
    assert_eq!(stock(&game.observation, 0, "food"), theater_food + 4);
    drive_until(&mut game, |view| {
        view["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_housing")
    });
    assert_eq!(game.observation["housing"]["player"], 0);
    game.apply(json!({"type":"choose_housing","player":0,"plan":{"placements":[],"released":{}}}));
    drive_until(&mut game, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    assert_eq!(game.observation["players"][0]["housing_pending"], false);
    assert_eq!(game.observation["players"][0]["housing"], json!([]));
    let conversions = body_events(&game.observation, "ability_conversion", ARTIST);
    assert_eq!(conversions.len(), 1);
    assert_eq!(conversions[0]["operation"], conversion);
    assert_eq!(conversions[0]["result"]["source"], conversion_source);
    assert_eq!(conversions[0]["result"]["input"], json!({"sheep":1}));
    assert_eq!(conversions[0]["result"]["output"], json!({"food":4}));
    assert_eq!(conversions[0]["result"]["bonus_points"], 0);
    let record = game.cli(&["record"]);
    let converted: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_effect"
                && entry["command"]["effect"]["source_card"] == ARTIST
        })
        .collect();
    assert_eq!(converted.len(), 1);
    assert_eq!(
        converted[0]["command"]["effect"],
        json!({"kind":"ability","source_card":ARTIST,"ability_index":1})
    );
    assert!(converted[0]["command"].get("key").is_none());
    assert_replay(&mut game);
    assert_undo(
        &mut game,
        0,
        &before_theater,
        &before_theater_record,
        "exchange-artist-undo",
    );
    assert_eq!(stock(&game.observation, 0, "sheep"), 1);
    assert!(body_events(&game.observation, "ability_conversion", ARTIST).is_empty());
    game.place(THEATER);
    game.apply(json!({"type":"choose_traveling_players","player":0}));
    drive_until(&mut game, |view| choice(view, ARTIST).is_some());
    game.apply(json!({"type":"finish_timing","player":0}));
    drive_until(&mut game, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    assert_eq!(stock(&game.observation, 0, "sheep"), 1);
    assert_eq!(stock(&game.observation, 0, "food"), theater_food);
    assert!(body_events(&game.observation, "ability_conversion", ARTIST).is_empty());
    assert_replay(&mut game);
}
