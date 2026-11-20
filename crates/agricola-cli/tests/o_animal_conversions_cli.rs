#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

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

fn drive_until(game: &mut Game, plan: &[[&str; 2]], stop: impl Fn(&Value) -> bool) {
    for _ in 0..1600 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = [
            "advance",
            "choose_effect",
            "finish_timing",
            "finish_action",
            "choose_traveling_players",
        ]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .or_else(|| {
            actions
                .iter()
                .filter(|action| action["type"] == "feed")
                .max_by_key(|action| action["food"].as_u64().unwrap())
        })
        .or_else(|| {
            let round = game.observation["round"].as_u64().unwrap() as usize;
            let reserved = plan
                .get(round - 1)
                .expect("animal route left its planned rounds");
            actions.iter().find(|action| {
                action["type"] == "place"
                    && action["player"] != 0
                    && FILLER_SPACES.contains(&action["space"].as_str().unwrap())
                    && !reserved.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "animal route stopped: round={}, player={}, pending={}, lifecycle={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["lifecycle"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("animal route exceeded its continuation bound");
}

fn turn(game: &mut Game, plan: &[[&str; 2]], round: u8, worker: usize) {
    drive_until(game, plan, |view| {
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

fn stored_food(view: &Value) -> u64 {
    view["cards"]["animal_states"]
        .as_array()
        .unwrap()
        .iter()
        .find(|state| state["source"]["source"]["card"] == "105023")
        .and_then(|state| state["holding"]["goods"]["food"].as_u64())
        .unwrap_or(0)
}

fn body_events<'a>(view: &'a Value, result: &str, card: &str) -> Vec<&'a Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == 0
                && event["boundary"].is_null()
                && event["result"]["type"] == result
                && event["result"]["source"]["source"]["source"]["card"] == card
        })
        .collect()
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "animal conversion public replay changed the observation"
    );
}

fn assert_normal_hand(game: &mut Game) {
    let owner = game.request(json!({"id":"animal-owner-hand","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    assert_eq!(owner["result"]["decks"], json!(["e", "o"]));
    for card in ["105018", "105023", "101166", "101157", "101161"] {
        assert!(
            owner["result"]["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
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

fn play(game: &mut Game, plan: &[[&str; 2]], round: u8, worker: usize, card: Option<&str>) {
    turn(game, plan, round, worker);
    game.place(plan[usize::from(round - 1)][worker]);
    if let Some(card) = card {
        game.choose_card(card);
        game.settle();
        assert!(game.owned(card));
    }
}

fn finish_housing(game: &mut Game, plan: &[[&str; 2]]) {
    drive_until(game, plan, |view| {
        view["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_housing")
    });
    assert_eq!(game.observation["housing"]["player"], 0);
    game.apply(json!({"type":"choose_housing","player":0,"plan":{"placements":[],"released":{}}}));
    game.settle();
}

fn assert_undo(game: &mut Game, before: &Value, before_record: &Value, id: &str) {
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", id]);
    for field in ["players", "cards", "spaces", "trace", "lifecycle_trace"] {
        assert!(
            game.observation[field] == before[field],
            "Undo changed {field}"
        );
    }
    assert!(game.cli(&["record"]) == *before_record);
    game.restart();
    assert_replay(game);
}

#[test]
fn lederhosen_normal_deal_stores_supply_food_after_real_sheep_cooking_and_preserves_retry_undo_replay()
 {
    let plan = [
        ["occupation", "p5_clay_3"],
        ["occupation", "day_laborer"],
        ["occupation", "starting_player"],
        ["major_or_minor", "sheep"],
    ];
    let mut game = Game::new_with_decks(59, "e,o");
    assert_normal_hand(&mut game);
    for (round, worker, card) in [
        (1, 0, Some("101166")),
        (1, 1, None),
        (2, 0, Some("101157")),
        (2, 1, None),
        (3, 0, Some("101161")),
        (3, 1, Some("105023")),
        (4, 0, Some("101001")),
    ] {
        play(&mut game, &plan, round, worker, card);
    }
    let activation = activation(&game.observation, "105023", json!({}));
    turn(&mut game, &plan, 4, 1);
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    game.place("sheep");
    let sheep = stock(&game.observation, "sheep");
    let food = stock(&game.observation, "food");
    assert!(sheep > 0);
    assert_eq!(stored_food(&game.observation), 0);
    assert_eq!(game.observation["housing"]["player"], 0);
    let cook = [
        "convert-card",
        "--player",
        "0",
        "--card",
        "101001",
        "--recipe-index",
        "1",
        "--units",
        &sheep.to_string(),
        "--id",
        "leder-cli-cook",
    ];
    game.cli_apply_for(0, &cook);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &cook);
    assert!(fs::read(&game.save).unwrap() == accepted);
    game.restart();
    drive_until(&mut game, &plan, |view| {
        view["lifecycle"]["subject"]["type"] == "card_animals"
            && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == "105023"
            && view["lifecycle"]["boundary"].is_null()
            && view["lifecycle"]["requires_choice"] == false
    });
    assert_eq!(stock(&game.observation, "sheep"), 0);
    assert_eq!(stock(&game.observation, "food"), food + 2 * sheep);
    assert_eq!(stored_food(&game.observation), 0);
    let source = game.observation["lifecycle"]["subject"]["source"].clone();
    assert_eq!(
        source["source"]["source"]["activation_event_id"],
        activation
    );
    let conversions: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "card_conversion"
                && event["result"]["source_card"] == "101001"
        })
        .collect();
    assert_eq!(conversions.len(), 1);
    assert_eq!(
        source["trigger_event_id"],
        conversions[0]["operation"]["event_id"]
    );
    assert_eq!(conversions[0]["result"]["input"], json!({"sheep":sheep}));
    assert_eq!(
        conversions[0]["result"]["output"],
        json!({"food":2 * sheep})
    );
    game.restart();
    let store = ["advance", "--id", "leder-cli-store-body"];
    game.cli_apply_for(0, &store);
    assert_eq!(stock(&game.observation, "food"), food + 2 * sheep);
    assert_eq!(stored_food(&game.observation), sheep);
    let stored = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &store);
    assert!(fs::read(&game.save).unwrap() == stored);
    game.restart();
    finish_housing(&mut game, &plan);
    let stores = body_events(&game.observation, "card_animals", "105023");
    assert_eq!(stores.len(), 1);
    assert!(stores[0]["result"]["source"] == source);
    assert_eq!(
        stores[0]["result"]["movement"],
        json!({"kind":"store_goods","good":"food","amount":sheep})
    );
    assert_eq!(stock(&game.observation, "food"), food + 2 * sheep);
    assert_eq!(stored_food(&game.observation), sheep);
    game.restart();
    assert_replay(&mut game);
    assert_undo(&mut game, &before, &before_record, "leder-cli-undo");
    assert_eq!(stored_food(&game.observation), 0);
    game.place("sheep");
    game.cli_apply_for(
        0,
        &[
            "convert-card",
            "--player",
            "0",
            "--card",
            "101001",
            "--recipe-index",
            "1",
            "--units",
            &sheep.to_string(),
            "--id",
            "leder-cli-cook-again",
        ],
    );
    drive_until(&mut game, &plan, |view| stored_food(view) == sheep);
    finish_housing(&mut game, &plan);
    assert_eq!(stock(&game.observation, "food"), food + 2 * sheep);
    assert_eq!(
        body_events(&game.observation, "card_animals", "105023").len(),
        1
    );
    game.restart();
    assert_replay(&mut game);
}
