#[allow(dead_code)]
mod support;

use agricola_core::cards::CardId;
use agricola_core::{Deck, Game as CoreGame};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const HOUSING: &str = "105020";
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
                    action["type"] == "place"
                        && (FILLER.contains(&action["space"].as_str().unwrap())
                            || game.observation["round"].as_u64().unwrap() >= 3
                                && ["forest", "reed_bank"]
                                    .contains(&action["space"].as_str().unwrap()))
                })
            })
            .unwrap_or_else(|| {
                panic!(
                    "Housing route stopped: round={}, player={}, pending={}, lifecycle={}",
                    game.observation["round"],
                    game.observation["decision_player"],
                    game.observation["pending"],
                    game.observation["lifecycle"]
                )
            })
            .clone();
        game.apply(command);
    }
    panic!("Housing continuation exceeded its bound");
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

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][0]["inventory"][good].as_u64().unwrap_or(0)
}

fn retry_cli(game: &mut Game, args: &[&str]) {
    game.cli_apply_for(0, args);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, args);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "retry changed save"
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

fn housing_option(view: &Value) -> Option<Value> {
    view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_effect_option"
                && action["option"]["movement"]["kind"] == "convert_stable_to_family_room"
        })
        .cloned()
}

fn play_housing(game: &mut Game, suffix: &str) -> Value {
    place_cli(game, "starting_player", &format!("housing-place-{suffix}"));
    retry_cli(
        game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            HOUSING,
            "--id",
            &format!("housing-play-{suffix}"),
        ],
    );
    drive_until(game, |view| housing_option(view).is_some());
    let choice = housing_option(&game.observation).unwrap();
    assert_eq!(
        choice["option"],
        json!({"kind":"farm_card_movement","movement":{"kind":"convert_stable_to_family_room","cell":2}})
    );
    choice
}

fn convert(game: &mut Game, choice: &Value, id: &str) {
    retry_cli(
        game,
        &[
            "choose-effect-option",
            "--player",
            "0",
            "--key",
            &choice["key"].to_string(),
            "--option",
            &choice["option"].to_string(),
            "--id",
            id,
        ],
    );
    drive_until(game, stable);
}

fn assert_replay(game: &mut Game) {
    assert!(stable(&game.observation));
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "public replay changed the stable observation"
    );
}

fn assert_converted(view: &Value) {
    let farm = &view["players"][0]["farm"];
    assert_eq!(farm["stables"], json!([2]));
    assert_eq!(farm["stable_family_room"], 2);
    assert_eq!(farm["cells"][2]["kind"], "empty");
    assert_eq!(
        farm["cells"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|cell| cell["kind"] == "room")
            .count(),
        2
    );
    let converted: Vec<_> = view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "card_farm_movement"
                && event["result"]["source"]["source"]["source"]["card"] == HOUSING
        })
        .collect();
    assert_eq!(converted.len(), 1);
    assert_eq!(converted[0]["operation"]["target"], "stable-room-convert");
    let plays: Vec<_> = view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["stage"] == "card_body" && entry["card"]["card"] == HOUSING)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({"wood":1,"reed":1}));
    assert_eq!(
        converted[0]["result"]["source"]["source"]["source"]["activation_event_id"],
        plays[0]["operation"]["event_id"]
    );
    assert_eq!(
        converted[0]["result"]["before"]["stable_family_room"],
        Value::Null
    );
    assert_eq!(converted[0]["result"]["after"]["stable_family_room"], 2);
    assert!(
        !view["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| {
                ["room-build", "house-extend"]
                    .contains(&event["operation"]["target"].as_str().unwrap())
            })
    );
}

#[test]
fn emergency_housing_normal_k_o_deal_builds_a_stable_then_grows_with_save_retry_undo_and_replay() {
    let seed = (0..1000)
        .find(|&seed| {
            CoreGame::with_decks(seed, 0, vec![Deck::K, Deck::O])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::EmergencyHousing)
        })
        .expect("a normal K/O deal with Emergency Housing");
    let mut game = Game::new_with_decks(seed, "k,o");
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(HOUSING))
    );
    turn(&mut game, 1, 0);
    place_cli(&mut game, "forest", "housing-wood");
    turn(&mut game, 1, 1);
    place_cli(&mut game, "reed_bank", "housing-reed");
    turn(&mut game, 2, 0);
    assert_eq!(stock(&game.observation, "wood"), 3);
    assert_eq!(stock(&game.observation, "reed"), 1);
    place_cli(&mut game, "build_rooms_or_stables", "housing-build");
    let plan = json!({"type":"build","rooms":[],"stables":[2]});
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_farm" && action["plan"] == plan)
    );
    retry_cli(
        &mut game,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &plan.to_string(),
            "--id",
            "housing-stable",
        ],
    );
    turn(&mut game, 2, 1);
    assert_eq!(
        game.observation["players"][0]["farm"]["stables"],
        json!([2])
    );
    assert_eq!(stock(&game.observation, "wood"), 1);
    let checkpoint = game.observation.clone();
    let checkpoint_record = game.cli(&["record"]);
    let choice = play_housing(&mut game, "first");
    assert_eq!(stock(&game.observation, "wood"), 0);
    assert_eq!(stock(&game.observation, "reed"), 0);
    let before = fs::read(&game.save).unwrap();
    let mut invalid = choice.clone();
    invalid["option"]["movement"]["cell"] = json!(12);
    let rejected = game.request(
        json!({"id":"housing-unbuilt-cell","method":"apply","command":invalid,"viewer":0}),
    );
    assert_eq!(rejected["ok"], false);
    assert!(
        fs::read(&game.save).unwrap() == before,
        "rejected cell changed save"
    );
    game.restart();
    convert(&mut game, &choice, "housing-convert-first");
    assert_converted(&game.observation);
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let saved_choice = saved["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "housing-convert-first")
        .unwrap();
    assert_eq!(saved_choice["command"], choice);
    let record = game.cli(&["record"]);
    let conversions: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_effect_option"
                && entry["command"]["effect"]["source_card"] == HOUSING
        })
        .collect();
    assert_eq!(conversions.len(), 1);
    assert_eq!(
        conversions[0]["command"],
        json!({"type":"choose_effect_option","player":0,
            "effect":{"kind":"ability","source_card":HOUSING,"ability_index":0},
            "option":choice["option"]})
    );
    assert!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["command"]["type"] == "choose_farm"
                && entry["command"]["plan"] == plan)
    );
    assert_replay(&mut game);

    retry_cli(
        &mut game,
        &["undo", "--player", "0", "--id", "housing-undo"],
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
            "Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == checkpoint_record,
        "Undo changed public record"
    );
    assert_replay(&mut game);
    let choice = play_housing(&mut game, "final");
    convert(&mut game, &choice, "housing-convert-final");
    assert_converted(&game.observation);
    let growth_round = (3..=7)
        .find(|&round| {
            turn(&mut game, round, 0);
            game.observation["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| {
                    action["type"] == "place" && action["space"] == "family_growth_then_minor"
                })
        })
        .expect("normal family growth must reveal by round seven");
    assert!((5..=7).contains(&growth_round));
    place_cli(&mut game, "family_growth_then_minor", "housing-grow");
    drive_until(&mut game, stable);
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(game.observation["players"][0]["newborns"], json!([2]));
    assert_converted(&game.observation);
    let growth: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["stage"] == "family_grow_body" && entry["actor"] == 0)
        .collect();
    assert_eq!(growth.len(), 1);
    assert_eq!(growth[0]["family"]["before_count"], 2);
    assert_eq!(growth[0]["family"]["after_count"], 3);
    assert_eq!(growth[0]["family"]["requires_room"], true);
    game.restart();
    assert_replay(&mut game);
}
