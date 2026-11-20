#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const NEUTRALITY: &str = "105016";
const SAFE_OCCUPATIONS: &[&str] = &[
    "101220", "101176", "101224", "101205", "101235", "101290", "101161", "101152", "101202",
    "101175",
];
const PLAN: [[&str; 2]; 3] = [
    ["forest", "occupation"],
    ["day_laborer", "occupation"],
    ["starting_player", "day_laborer"],
];
const FILLER: &[&str] = &[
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

fn stable(view: &Value) -> bool {
    view["phase"] == "work" && view["pending"].is_null() && view["lifecycle"].is_null()
}

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..2400 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = [
            "advance",
            "finish_timing",
            "choose_effect",
            "choose_effect_option",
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
            let round = game.observation["round"].as_u64()? as usize;
            let desired = PLAN.get(round - 1);
            actions.iter().find(|action| {
                action["type"] == "place"
                    && FILLER.contains(&action["space"].as_str().unwrap())
                    && desired
                        .is_none_or(|spaces| !spaces.contains(&action["space"].as_str().unwrap()))
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Neutrality route stopped in round {} for player {}: pending={}, lifecycle={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["lifecycle"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Neutrality continuation exceeded its bound");
}

fn turn(game: &mut Game, round: u8, player: usize, used: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && stable(view)
            && view["current_player"] == player
            && view["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|space| !space.is_null())
                .count()
                == used
    });
}

fn settle(game: &mut Game) {
    drive_until(game, stable);
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let before = fs::read(&game.save).unwrap();
    let viewer = command
        .get("player")
        .cloned()
        .unwrap_or_else(|| game.observation["decision_player"].clone());
    let response = game.request(json!({"id":id,"method":"apply","viewer":viewer,
        "command":command}));
    assert!(
        response["ok"] == false,
        "{id}: expected rejection, got status {} and error {}",
        response["ok"],
        response["error"]
    );
    assert!(
        fs::read(&game.save).unwrap() == before,
        "rejected Neutrality command changed the save"
    );
}

fn point_bodies(view: &Value) -> Vec<&Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "card_points"
                && event["result"]["source"]["card"] == NEUTRALITY
        })
        .collect()
}

#[track_caller]
fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(replay == live, "Neutrality public replay changed state");
}

fn assert_undo(game: &mut Game, before: &Value, record: &Value, id: &str) {
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", id]);
    for field in [
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "starting_player",
        "round_starting_player",
    ] {
        assert!(
            game.observation[field] == before[field],
            "Undo changed {field}"
        );
    }
    assert!(game.cli(&["record"]) == *record, "Undo changed the record");
    game.restart();
    assert_replay(game);
}

fn choose_neutrality(game: &mut Game, id: &str) {
    reject(
        game,
        "neutrality-wrong-owner",
        json!({"type":"choose_card","player":1,"card":NEUTRALITY,
            "cost":{"kind":"resources"}}),
    );
    let command = [
        "choose-card",
        "--player",
        "0",
        "--card",
        NEUTRALITY,
        "--id",
        id,
    ];
    game.cli_apply_for(0, &command);
    let accepted = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, &command);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "Neutrality selection retry changed the save"
    );
    settle(game);
    assert!(game.owned(NEUTRALITY));
    assert!(point_bodies(&game.observation).is_empty());
}

#[test]
fn normal_e_o_neutrality_awards_next_round_family_points_delays_placement_and_expires_after_replay()
{
    let mut game = Game::new_with_decks_and_starting_player(104, "e,o", 1);
    assert_eq!(game.observation["round_starting_player"], 1);
    let own_view = game.request(json!({"id":"neutrality-own-hand","method":"observe","player":0}));
    assert_eq!(own_view["ok"], true);
    let hand = own_view["result"]["cards"]["hand"].as_array().unwrap();
    assert!(hand.contains(&json!(NEUTRALITY)));
    let occupations: Vec<_> = hand
        .iter()
        .filter(|card| SAFE_OCCUPATIONS.contains(&card.as_str().unwrap()))
        .take(2)
        .cloned()
        .collect();
    assert_eq!(occupations.len(), 2);
    for (index, (round, worker, space)) in [
        (1, 0, "forest"),
        (1, 1, "occupation"),
        (2, 0, "day_laborer"),
        (2, 1, "occupation"),
    ]
    .into_iter()
    .enumerate()
    {
        turn(&mut game, round, 0, worker);
        game.place(space);
        if index == 1 || index == 3 {
            let card = occupations[(index - 1) / 2].clone();
            assert!(
                game.observation["legal_actions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|action| { action["type"] == "choose_card" && action["card"] == card })
            );
            game.apply(json!({"type":"choose_card","player":0,"card":card,
                "cost":{"kind":"resources"}}));
        }
        settle(&mut game);
    }

    turn(&mut game, 3, 0, 0);
    assert_eq!(game.observation["round_starting_player"], 1);
    assert_eq!(
        game.observation["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    reject(
        &mut game,
        "neutrality-outside-minor-action",
        json!({"type":"choose_card","player":0,"card":NEUTRALITY,
            "cost":{"kind":"resources"}}),
    );
    let before = game.observation.clone();
    let record = game.cli(&["record"]);
    game.place("starting_player");
    choose_neutrality(&mut game, "neutrality-first-selection");
    assert_eq!(game.observation["starting_player"], 0);
    assert_eq!(game.observation["round_starting_player"], 1);
    assert_replay(&mut game);
    assert_undo(&mut game, &before, &record, "neutrality-undo-card");
    assert!(!game.owned(NEUTRALITY));
    game.place("starting_player");
    choose_neutrality(&mut game, "neutrality-second-selection");
    let activation = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == NEUTRALITY)
        .unwrap();
    assert_eq!(activation["card"]["payment"], json!({}));
    let source = json!({"card":NEUTRALITY,"owner":0,
        "event_id":activation["operation"]["event_id"],"round":3});
    turn(&mut game, 3, 0, 1);
    game.place("day_laborer");

    drive_until(&mut game, |view| {
        view["round"] == 4
            && view["lifecycle"]["operation"]["target"] == "bonus-points"
            && view["lifecycle"]["boundary"].is_null()
    });
    assert!(point_bodies(&game.observation).is_empty());
    let round_start = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["round"] == 4
                && event["operation"]["target"] == "round"
                && event["boundary"] == "start"
        })
        .unwrap()["operation"]["event_id"]
        .clone();
    assert_eq!(
        game.observation["lifecycle"]["operation"]["parent_event_id"],
        round_start
    );
    assert_eq!(game.observation["lifecycle"]["actor"], 0);
    game.restart();
    let point_command = ["advance", "--id", "neutrality-points-body"];
    game.cli_apply_for(0, &point_command);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &point_command);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "point Body retry changed the save"
    );
    let bodies = point_bodies(&game.observation);
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["actor"], 0);
    assert_eq!(bodies[0]["round"], 4);
    assert_eq!(bodies[0]["result"]["source"], source);
    assert_eq!(bodies[0]["result"]["bonus_points"], 2);
    assert_eq!(bodies[0]["operation"]["parent_event_id"], round_start);
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(
        game.observation["players"]
            .as_array()
            .unwrap()
            .iter()
            .all(|player| { player["guest_workers"].as_array().unwrap().is_empty() })
    );
    game.restart();

    turn(&mut game, 4, 1, 0);
    assert_replay(&mut game);
    assert_eq!(game.observation["round_starting_player"], 0);
    assert_eq!(game.observation["starting_player"], 0);
    assert!(
        game.observation["worker_availability"][0]
            .as_array()
            .unwrap()
            .iter()
            .all(|worker| { worker["kind"] == "waiting_for_earlier_people" })
    );
    reject(
        &mut game,
        "neutrality-owner-cannot-place-early",
        json!({"type":"place","player":0,"worker":0,"space":"forest"}),
    );
    game.place("starting_player");
    settle(&mut game);
    assert_eq!(game.observation["starting_player"], 1);
    assert_eq!(game.observation["round_starting_player"], 0);
    turn(&mut game, 4, 0, 0);
    assert!(
        game.observation["players"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .all(|player| {
                player["workers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|space| !space.is_null())
            })
    );
    assert!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .iter()
            .all(Value::is_null)
    );
    let before = game.observation.clone();
    let record = game.cli(&["record"]);
    let placement = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "place" && FILLER.contains(&action["space"].as_str().unwrap())
        })
        .unwrap()
        .clone();
    game.apply_id("neutrality-late-placement", placement.clone());
    let accepted = fs::read(&game.save).unwrap();
    game.apply_id("neutrality-late-placement", placement.clone());
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "late placement retry changed the save"
    );
    game.restart();
    settle(&mut game);
    assert_replay(&mut game);
    assert_undo(
        &mut game,
        &before,
        &record,
        "neutrality-undo-late-placement",
    );
    game.apply(placement);
    settle(&mut game);

    turn(&mut game, 5, 1, 0);
    assert_eq!(game.observation["round_starting_player"], 1);
    assert!(
        game.observation["worker_availability"][0]
            .as_array()
            .unwrap()
            .iter()
            .all(|worker| { worker["kind"] == "available" })
    );
    turn(&mut game, 5, 0, 0);
    assert!(
        game.observation["players"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .any(|player| {
                player["workers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(Value::is_null)
            })
    );
    assert_eq!(point_bodies(&game.observation).len(), 1);
    game.restart();
    assert_replay(&mut game);
}
