#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const FILLER_SPACES: &[&str] = &[
    "grain_seeds",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
    "p5_wood_4",
    "p5_clay_3",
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
            actions
                .iter()
                .filter(|action| action["type"] == "feed")
                .max_by_key(|action| action["food"].as_u64().unwrap())
        })
        .or_else(|| {
            actions.iter().find(|action| {
                action["type"] == "place"
                    && action["player"] != 0
                    && FILLER_SPACES.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Spielefest route stopped in round {} at player {}",
                game.observation["round"], game.observation["decision_player"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Spielefest route exceeded its continuation bound");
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
                .filter(|location| !location.is_null())
                .count()
                == worker
    });
}

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn earned_points(view: &Value, player: usize) -> u64 {
    view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == player
                && event["stage"] == "action_use_body"
                && event["action_use"]["card_space_bonus"]["source"]["card"] == "105014"
        })
        .map(|event| {
            event["action_use"]["card_space_bonus"]["points"]
                .as_u64()
                .unwrap()
        })
        .sum()
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Spielefest public replay changed the observation"
    );
}

#[test]
fn spielefest_normal_e_o_deal_pays_visitor_fee_before_earned_points_and_preserves_retry_undo_replay()
 {
    let mut game = Game::new_with_decks_and_starting_player(68, "e,o", 1);
    let owner = game.request(json!({"id":"spielefest-owner-hand","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    for card in ["105014", "101161", "101176", "101202"] {
        assert!(
            owner["result"]["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    for (round, worker, space, card) in [
        (1, 0, "forest", None),
        (1, 1, "occupation", Some("101161")),
        (2, 0, "day_laborer", None),
        (2, 1, "occupation", Some("101176")),
        (3, 0, "occupation", Some("101202")),
    ] {
        turn(&mut game, round, 0, worker);
        game.place(space);
        if let Some(card) = card {
            game.choose_card(card);
            game.settle();
            assert!(game.owned(card));
        }
    }
    turn(&mut game, 3, 0, 1);
    assert_eq!(
        game.observation["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(stock(&game.observation, 0, "wood"), 3);
    assert_eq!(stock(&game.observation, 0, "food"), 3);
    game.place("starting_player");
    game.choose_card("105014");
    game.settle();
    assert!(game.owned("105014"));
    assert_eq!(stock(&game.observation, 0, "wood"), 1);
    assert_eq!(stock(&game.observation, 0, "food"), 0);
    assert_eq!(earned_points(&game.observation, 0), 0);
    let source = game.observation["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == "spielefest")
        .unwrap()["source"]["source"]
        .clone();
    assert_eq!(source["card"], "105014");
    assert_eq!(source["owner"], 0);
    assert!(source["activation_event_id"].is_u64());
    let played: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == "105014")
        .collect();
    assert_eq!(played.len(), 1);
    assert!(played[0]["card"]["payment"] == json!({"wood":2,"food":3}));
    assert!(played[0]["operation"]["event_id"] == source["activation_event_id"]);
    game.restart();

    turn(&mut game, 4, 0, 0);
    game.place("grain_seeds");
    turn(&mut game, 4, 1, 0);
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let visitor_food = stock(&before, 1, "food");
    assert!(visitor_food >= 1);
    assert_eq!(stock(&before, 0, "food"), 0);
    let visit = [
        "place",
        "--player",
        "1",
        "--worker",
        "0",
        "--space",
        "spielefest",
        "--id",
        "spielefest-cli-visit",
    ];
    game.cli_apply_for(1, &visit);
    let placed = fs::read(&game.save).unwrap();
    game.cli_apply_for(1, &visit);
    assert!(fs::read(&game.save).unwrap() == placed);
    game.restart();
    drive_until(&mut game, |view| {
        view["lifecycle"]["subject"]["type"] == "action_space_fee"
            && view["lifecycle"]["boundary"].is_null()
    });
    assert_eq!(stock(&game.observation, 0, "food"), 0);
    assert_eq!(stock(&game.observation, 1, "food"), visitor_food);
    assert_eq!(earned_points(&game.observation, 1), 0);
    assert!(game.observation["lifecycle"]["subject"]["fee"]["source"] == source);
    game.restart();
    let pay = ["advance", "--id", "spielefest-cli-pay-visitor"];
    game.cli_apply_for(1, &pay);
    assert_eq!(stock(&game.observation, 0, "food"), 1);
    assert_eq!(stock(&game.observation, 1, "food"), visitor_food - 1);
    assert_eq!(earned_points(&game.observation, 1), 0);
    let paid = fs::read(&game.save).unwrap();
    game.cli_apply_for(1, &pay);
    assert!(fs::read(&game.save).unwrap() == paid);
    game.restart();
    game.settle();
    assert_eq!(earned_points(&game.observation, 1), 2);
    assert_eq!(earned_points(&game.observation, 0), 0);
    let completed = game.observation.clone();
    let awards: Vec<_> = completed["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == 1
                && event["space"] == "spielefest"
                && event["stage"] == "action_use_body"
        })
        .collect();
    assert_eq!(awards.len(), 1);
    assert!(awards[0]["action_use"]["card_space_bonus"]["source"] == source);
    assert_eq!(awards[0]["action_use"]["card_space_bonus"]["points"], 2);
    let transfers: Vec<_> = completed["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == 1
                && event["boundary"].is_null()
                && event["subject"]["type"] == "action_space_fee"
                && event["subject"]["fee"]["source"] == source
        })
        .collect();
    assert_eq!(transfers.len(), 1);
    assert!(
        transfers[0]["result"]
            == json!({"type":"player_transfer","recipient":0,"goods":{"food":1}})
    );
    assert!(transfers[0]["operation"]["parent_event_id"] == awards[0]["operation"]["event_id"]);
    assert!(!completed["trace"].as_array().unwrap().iter().any(|event| {
        event["actor"] == 1 && event["space"] == "spielefest" && event["stage"] == "goods_take_body"
    }));
    let record = game.cli(&["record"]);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["command"]["type"] == "place"
                && entry["command"]["space"] == "spielefest")
            .count(),
        1
    );
    game.restart();
    assert_replay(&mut game);

    game.cli_apply_for(1, &["undo", "--player", "1", "--id", "spielefest-cli-undo"]);
    for field in ["players", "cards", "spaces", "trace", "lifecycle_trace"] {
        assert!(
            game.observation[field] == before[field],
            "Undo changed {field}"
        );
    }
    assert!(game.cli(&["record"]) == before_record);
    assert_eq!(stock(&game.observation, 0, "food"), 0);
    assert_eq!(stock(&game.observation, 1, "food"), visitor_food);
    assert_eq!(earned_points(&game.observation, 1), 0);
    game.restart();
    assert_replay(&mut game);
    game.cli_apply_for(
        1,
        &[
            "place",
            "--player",
            "1",
            "--worker",
            "0",
            "--space",
            "spielefest",
            "--id",
            "spielefest-cli-visit-again",
        ],
    );
    game.settle();
    assert_eq!(stock(&game.observation, 0, "food"), 1);
    assert_eq!(stock(&game.observation, 1, "food"), visitor_food - 1);
    assert_eq!(earned_points(&game.observation, 1), 2);
    assert_eq!(earned_points(&game.observation, 0), 0);
    let transfers = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == 1
                && event["boundary"].is_null()
                && event["subject"]["type"] == "action_space_fee"
                && event["subject"]["fee"]["source"] == source
        })
        .count();
    assert_eq!(transfers, 1);
    game.restart();
    assert_replay(&mut game);
}
