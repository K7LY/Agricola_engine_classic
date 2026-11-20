#[allow(dead_code)]
mod support;

use agricola_core::Game as CoreGame;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const GUEST: &str = "105017";
const FILLER: &[&str] = &[
    "p5_wood_4",
    "p5_clay_3",
    "clay_pit",
    "fishing",
    "grain_seeds",
    "day_laborer",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn stable(view: &Value) -> bool {
    view["phase"] == "work" && view["pending"].is_null() && view["lifecycle"].is_null()
}

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..1800 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let mandatory = game.observation["timing"]["choices"]
            .as_array()
            .and_then(|choices| {
                choices
                    .iter()
                    .find(|choice| choice["execution"] == "mandatory")
            });
        let command = actions
            .iter()
            .find(|action| action["type"] == "advance")
            .or_else(|| {
                mandatory.and_then(|choice| {
                    ["choose_effect_option", "choose_effect"]
                        .iter()
                        .find_map(|kind| {
                            actions.iter().find(|action| {
                                action["type"] == *kind && action["key"] == choice["key"]
                            })
                        })
                })
            })
            .or_else(|| {
                ["finish_timing", "finish_action", "choose_traveling_players"]
                    .iter()
                    .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
            })
            .or_else(|| {
                actions
                    .iter()
                    .filter(|action| action["type"] == "feed")
                    .max_by_key(|action| action["food"].as_u64().unwrap())
            })
            .or_else(|| {
                actions.iter().find(|action| {
                    ["place", "place_guest"].contains(&action["type"].as_str().unwrap())
                        && (FILLER.contains(&action["space"].as_str().unwrap())
                            || game.observation["round"].as_u64().unwrap() >= 5
                                && ["forest", "reed_bank", "starting_player"]
                                    .contains(&action["space"].as_str().unwrap()))
                })
            })
            .unwrap_or_else(|| {
                panic!(
                    "Guest Worker route stopped: round={}, player={}, pending={}, lifecycle={}",
                    game.observation["round"],
                    game.observation["decision_player"],
                    game.observation["pending"],
                    game.observation["lifecycle"]
                )
            })
            .clone();
        game.apply(command);
    }
    panic!("Guest Worker continuation exceeded its bound");
}

fn turn(game: &mut Game, round: u8, used: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["current_player"] == 0
            && stable(view)
            && view["players"][0]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|space| !space.is_null())
                .count()
                == used
    });
}

fn retry_cli(game: &mut Game, args: &[&str]) {
    game.cli_apply_for(0, args);
    let accepted = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, args);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "retry changed the save"
    );
    game.restart();
}

fn place_cli(game: &mut Game, space: &str, id: &str) {
    let worker =
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|action| action["type"] == "place" && action["space"] == space)
            .unwrap_or_else(|| {
                panic!("{space} unavailable in round {}", game.observation["round"])
            })["worker"]
            .to_string();
    game.cli_apply_for(
        0,
        &[
            "place", "--player", "0", "--worker", &worker, "--space", space, "--id", id,
        ],
    );
    game.settle();
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Guest Worker public replay changed the observation"
    );
}

fn assert_people(view: &Value) {
    let player = &view["players"][0];
    assert_eq!(player["workers"].as_array().unwrap().len(), 2);
    assert_eq!(player["newborns"], json!([]));
    assert_eq!(player["guest_workers"].as_array().unwrap().len(), 1);
    assert_eq!(player["guest_workers"][0]["round"], 5);
    assert_eq!(
        player["farm"]["cells"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|cell| cell["kind"] == "room")
            .count(),
        3
    );
    assert!(
        !view["trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["actor"] == 0 && entry["stage"] == "family_grow_body")
    );
}

fn play_guest(game: &mut Game, suffix: &str) {
    place_cli(game, "starting_player", &format!("guest-start-{suffix}"));
    retry_cli(
        game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            GUEST,
            "--id",
            &format!("guest-card-{suffix}"),
        ],
    );
    drive_until(game, stable);
    assert_people(&game.observation);
    assert!(game.observation["players"][0]["guest_workers"][0]["space"].is_null());
    let plays: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["stage"] == "card_body" && entry["card"]["card"] == GUEST)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({}));
}

#[test]
fn guest_worker_normal_k_o_room_build_feeds_in_play_round_and_preserves_retry_undo_and_replay() {
    let seed = (0..1000)
        .find(|&seed| {
            let setup = CoreGame::with_decks(seed, 0, vec![Deck::K, Deck::O])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            setup.hands[0].contains(&CardId::GuestWorker)
                && setup.round_order[4] == "family_growth_then_minor"
        })
        .expect("a normal K/O deal with Guest Worker and round-five family growth");
    let mut game = Game::new_with_decks(seed, "k,o");
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(GUEST))
    );
    for (round, used, space) in [
        (1, 0, "forest"),
        (1, 1, "reed_bank"),
        (2, 0, "forest"),
        (2, 1, "reed_bank"),
    ] {
        turn(&mut game, round, used);
        place_cli(&mut game, space, &format!("guest-resource-{round}-{used}"));
    }
    turn(&mut game, 3, 0);
    assert_eq!(game.observation["players"][0]["inventory"]["wood"], 6);
    assert_eq!(game.observation["players"][0]["inventory"]["reed"], 2);
    place_cli(&mut game, "build_rooms_or_stables", "guest-build-room");
    let plan = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_farm"
                && action["plan"]["type"] == "build"
                && action["plan"]["rooms"]
                    .as_array()
                    .is_some_and(|rooms| rooms.len() == 1)
                && action["plan"]["stables"] == json!([])
        })
        .unwrap()["plan"]
        .clone();
    retry_cli(
        &mut game,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &plan.to_string(),
            "--id",
            "guest-room-plan",
        ],
    );
    turn(&mut game, 3, 1);
    assert_eq!(game.observation["players"][0]["inventory"]["wood"], 1);
    assert_eq!(
        game.observation["players"][0]["inventory"]["reed"]
            .as_u64()
            .unwrap_or(0),
        0
    );
    place_cli(&mut game, "starting_player", "guest-keep-start");
    drive_until(&mut game, stable);
    turn(&mut game, 4, 0);
    let checkpoint = game.observation.clone();
    let checkpoint_record = game.cli(&["record"]);
    play_guest(&mut game, "first");
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert!(
        save["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["id"] == "guest-card-first" && entry["command"]["card"] == GUEST)
    );
    assert_replay(&mut game);
    retry_cli(
        &mut game,
        &["undo", "--player", "0", "--id", "guest-undo-card"],
    );
    for field in [
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "pending",
        "timing",
        "phase",
        "current_player",
    ] {
        assert!(
            game.observation[field] == checkpoint[field],
            "card Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == checkpoint_record,
        "card Undo changed the record"
    );
    assert_replay(&mut game);
    play_guest(&mut game, "final");
    turn(&mut game, 4, 1);
    assert!(
        !game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "place_guest")
    );
    place_cli(&mut game, "forest", "guest-last-family-play-round");
    drive_until(&mut game, |view| {
        view["round"] == 4 && view["feeding"]["player"] == 0
    });
    assert_eq!(game.observation["feeding"]["required"], 6);
    assert_people(&game.observation);
    turn(&mut game, 5, 0);
    assert_people(&game.observation);
    let growth = game.observation["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == "family_growth_then_minor")
        .unwrap();
    assert_eq!(growth["occupants"], json!([]));
    assert!(
        !game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |action| action["type"] == "place" && action["space"] == "family_growth_then_minor"
            ),
        "the permanent guest must occupy the third room"
    );
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .contains(&json!({"type":"place_guest","player":0,"guest":0,"space":"forest"}))
    );
    let guest_checkpoint = game.observation.clone();
    let guest_record = game.cli(&["record"]);
    let place = [
        "place-guest",
        "--player",
        "0",
        "--guest",
        "0",
        "--space",
        "forest",
        "--id",
        "guest-place-first",
    ];
    retry_cli(&mut game, &place);
    drive_until(&mut game, stable);
    assert_eq!(
        game.observation["players"][0]["guest_workers"][0]["space"],
        "forest"
    );
    assert_people(&game.observation);
    assert_replay(&mut game);
    retry_cli(
        &mut game,
        &["undo", "--player", "0", "--id", "guest-undo-place"],
    );
    for field in [
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "pending",
        "timing",
        "current_player",
    ] {
        assert!(
            game.observation[field] == guest_checkpoint[field],
            "placement Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == guest_record,
        "placement Undo changed the record"
    );
    retry_cli(
        &mut game,
        &[
            "place-guest",
            "--player",
            "0",
            "--guest",
            "0",
            "--space",
            "forest",
            "--id",
            "guest-place-final",
        ],
    );
    drive_until(&mut game, stable);
    let record = game.cli(&["record"]);
    let commands = record["commands"].as_array().unwrap();
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry["command"]["type"] == "place_guest")
            .count(),
        1
    );
    assert!(
        commands
            .iter()
            .any(|entry| entry["command"]["type"] == "choose_farm"
                && entry["command"]["plan"] == plan)
    );
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry["command"]["type"] == "choose_card"
                && entry["command"]["card"] == GUEST)
            .count(),
        1
    );
    assert!(
        !commands
            .iter()
            .any(|entry| ["advance", "undo"].contains(&entry["command"]["type"].as_str().unwrap()))
    );
    assert_replay(&mut game);
    turn(&mut game, 6, 0);
    assert_people(&game.observation);
    assert!(game.observation["players"][0]["guest_workers"][0]["space"].is_null());
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "place_guest" && action["guest"] == 0)
    );
    game.restart();
    assert_replay(&mut game);
}
