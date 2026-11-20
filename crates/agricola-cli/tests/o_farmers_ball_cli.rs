#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const BALL: &str = "105015";
const OCCUPATIONS: [&str; 3] = ["101154", "101186", "101201"];
const FILLER: &[&str] = &[
    "clay_pit",
    "reed_bank",
    "forest",
    "p5_wood_4",
    "p5_clay_3",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..1800 {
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
            let player = game.observation["decision_player"].as_u64()?;
            let preferred = match player {
                1 => "grain_seeds",
                3 => "fishing",
                _ => "",
            };
            actions.iter().find(|action| {
                action["type"] == "place" && player != 0 && action["space"] == preferred
            })
        })
        .or_else(|| {
            actions.iter().find(|action| {
                action["type"] == "place"
                    && action["player"] != 0
                    && FILLER.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Farmers Ball route stopped in round {} for player {}: pending={}, timing={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["timing"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Farmers Ball continuation exceeded its bound");
}

fn turn(game: &mut Game, round: u8, used: usize) {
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
                == used
    });
}

fn food(view: &Value, player: usize) -> u64 {
    view["players"][player]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0)
}

fn bodies(view: &Value, player: usize) -> Vec<&Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == player
                && event["boundary"].is_null()
                && event["result"]["type"] == "table_conversion"
                && event["result"]["source"]["card"] == BALL
        })
        .collect()
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let before = fs::read(&game.save).unwrap();
    let response = game.request(json!({"id":id,"method":"apply","viewer":command["player"],
        "command":command}));
    assert_eq!(response["ok"], false, "{response}");
    assert!(
        fs::read(&game.save).unwrap() == before,
        "rejected command changed the save"
    );
}

fn offer(game: &mut Game, player: usize) -> Value {
    drive_until(game, |view| view["table_conversion"]["player"] == player);
    let offer = game.observation["table_conversion"].clone();
    assert_eq!(game.observation["decision_player"], player);
    assert_eq!(offer["input"], json!({"food":5}));
    assert_eq!(offer["output"], json!({}));
    assert_eq!(offer["bonus_points"], 3);
    assert_eq!(offer["offer"]["source"]["card"], BALL);
    assert_eq!(offer["offer"]["source"]["owner"], 0);
    offer["offer"].clone()
}

fn choose(game: &mut Game, player: usize, reference: &Value, accept: bool, suffix: &str) {
    let reference = reference.to_string();
    let player = player.to_string();
    let id = format!("farmers-ball-{suffix}");
    let command = [
        "choose-table-conversion",
        "--player",
        &player,
        "--offer",
        &reference,
        "--accept",
        if accept { "true" } else { "false" },
        "--id",
        &id,
    ];
    game.restart();
    game.cli_apply_for(player.parse().unwrap(), &command);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(player.parse().unwrap(), &command);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "table decision retry changed the save"
    );
    game.restart();
}

fn open_ball(game: &mut Game) -> Value {
    game.place("starting_player");
    game.choose_card(BALL);
    let reference = offer(game, 0);
    let activation = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == BALL)
        .unwrap();
    assert_eq!(activation["card"]["payment"], json!({}));
    assert_eq!(
        reference["source"]["activation_event_id"],
        activation["operation"]["event_id"]
    );
    reference
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(replay == live, "Farmers Ball public replay changed state");
}

#[test]
fn normal_e_o_deal_offers_each_seat_once_and_allows_food_conversion_before_payment() {
    let mut game = Game::new_with_decks(3, "e,o");
    let owner = game.request(json!({"id":"ball-initial-hand","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    assert_eq!(owner["result"]["decks"], json!(["e", "o"]));
    for card in OCCUPATIONS.into_iter().chain([BALL]) {
        assert!(
            owner["result"]["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    for (index, occupation) in OCCUPATIONS.into_iter().enumerate() {
        let round = index as u8 + 1;
        turn(&mut game, round, 0);
        game.place("occupation");
        game.choose_card(occupation);
        turn(&mut game, round, 1);
        game.place("day_laborer");
    }
    turn(&mut game, 4, 0);
    assert_eq!(
        game.observation["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let checkpoint = game.observation.clone();
    let record = game.cli(&["record"]);
    let initial_food = food(&checkpoint, 0);
    assert!(initial_food >= 5);
    let first = open_ball(&mut game);
    assert_replay(&mut game);
    for (id, invalid) in [
        (
            "wrong-seat",
            json!({"type":"choose_table_conversion","player":1,"offer":first,"accept":false}),
        ),
        ("stale-opportunity", {
            let mut value = first.clone();
            value["opportunity_event_id"] = json!(0);
            json!({"type":"choose_table_conversion","player":0,"offer":value,"accept":true})
        }),
        ("wrong-activation", {
            let mut value = first.clone();
            value["source"]["activation_event_id"] = json!(0);
            json!({"type":"choose_table_conversion","player":0,"offer":value,"accept":true})
        }),
        ("wrong-owner", {
            let mut value = first.clone();
            value["source"]["owner"] = json!(1);
            json!({"type":"choose_table_conversion","player":0,"offer":value,"accept":true})
        }),
        ("wrong-source", {
            let mut value = first.clone();
            value["source"]["card"] = json!("105019");
            json!({"type":"choose_table_conversion","player":0,"offer":value,"accept":true})
        }),
    ] {
        reject(&mut game, id, invalid);
    }
    choose(&mut game, 0, &first, true, "initial-owner");
    offer(&mut game, 1);
    assert_eq!(food(&game.observation, 0), initial_food - 5);
    assert_eq!(bodies(&game.observation, 0).len(), 1);
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "ball-before-foreign-undo"],
    );
    for field in [
        "players",
        "cards",
        "spaces",
        "pending",
        "lifecycle",
        "timing",
        "table_conversion",
    ] {
        assert!(
            game.observation[field] == checkpoint[field],
            "Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == record,
        "Undo changed the prior record"
    );
    game.restart();
    assert_replay(&mut game);

    let owner_reference = open_ball(&mut game);
    reject(
        &mut game,
        "offer-from-undone-play",
        json!({"type":"choose_table_conversion",
        "player":0,"offer":first,"accept":true}),
    );
    choose(&mut game, 0, &owner_reference, true, "owner");
    let foreign_reference = offer(&mut game, 1);
    assert_ne!(
        foreign_reference["opportunity_event_id"],
        owner_reference["opportunity_event_id"]
    );
    assert_eq!(foreign_reference["source"], owner_reference["source"]);
    assert_replay(&mut game);
    let hidden = game.request(json!({"id":"ball-other-seat","method":"observe","player":0}));
    assert_eq!(hidden["ok"], true);
    assert!(
        hidden["result"]["legal_actions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        hidden["result"]["cards"]["hand"],
        Value::Array(
            checkpoint["cards"]["hand"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|card| **card != BALL)
                .cloned()
                .collect()
        )
    );
    let before_conversion = food(&game.observation, 1);
    assert!(before_conversion < 5);
    assert!(
        game.observation["players"][1]["inventory"]["grain"]
            .as_u64()
            .unwrap()
            >= 2
    );
    reject(
        &mut game,
        "foreign-needs-food",
        json!({"type":"choose_table_conversion",
        "player":1,"offer":foreign_reference,"accept":true}),
    );
    game.apply(json!({"type":"convert_raw","player":1,"good":"grain","amount":2}));
    let renewed_reference = offer(&mut game, 1);
    assert_eq!(renewed_reference, foreign_reference);
    assert_eq!(food(&game.observation, 1), before_conversion + 2);
    reject(
        &mut game,
        "foreign-conversion-blocks-undo",
        json!({"type":"undo","player":0}),
    );
    choose(&mut game, 1, &foreign_reference, true, "foreign");
    let poor_reference = offer(&mut game, 2);
    assert_eq!(food(&game.observation, 1), before_conversion + 2 - 5);
    reject(
        &mut game,
        "old-foreign-offer",
        json!({"type":"choose_table_conversion",
        "player":1,"offer":foreign_reference,"accept":true}),
    );
    assert!(food(&game.observation, 2) < 5);
    reject(
        &mut game,
        "poor-seat-cannot-pay",
        json!({"type":"choose_table_conversion",
        "player":2,"offer":poor_reference,"accept":true}),
    );
    choose(&mut game, 2, &poor_reference, false, "poor-decline");
    let rich_reference = offer(&mut game, 3);
    let rich_food = food(&game.observation, 3);
    assert!(rich_food >= 5);
    choose(&mut game, 3, &rich_reference, false, "rich-decline");
    let last_reference = offer(&mut game, 4);
    assert_eq!(food(&game.observation, 3), rich_food);
    choose(&mut game, 4, &last_reference, false, "last-decline");
    drive_until(&mut game, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    assert!(game.observation["table_conversion"].is_null());
    for player in 0..5 {
        let events = bodies(&game.observation, player);
        assert_eq!(events.len(), usize::from(player < 2));
        for event in events {
            assert_eq!(event["result"]["input"], json!({"food":5}));
            assert_eq!(event["result"]["output"], json!({}));
            assert_eq!(event["result"]["bonus_points"], 3);
            assert_eq!(event["result"]["source"], owner_reference["source"]);
            let reference = if player == 0 {
                &owner_reference
            } else {
                &foreign_reference
            };
            assert_eq!(
                event["operation"]["parent_event_id"],
                reference["opportunity_event_id"]
            );
        }
    }
    assert_eq!(food(&game.observation, 0), initial_food - 5);
    reject(
        &mut game,
        "foreign-payment-blocks-undo",
        json!({"type":"undo","player":0}),
    );
    game.restart();
    assert_replay(&mut game);
}
