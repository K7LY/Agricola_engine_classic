#[allow(dead_code)]
mod support;

use agricola_core::cards::{CardId, Deck};
use agricola_core::farm::{AnimalPen, CellId, Farm};
use agricola_core::{Game as CoreGame, Inventory};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const WINE_CELLAR: &str = "107019";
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

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn drive_until(game: &mut Game, reserved: &[&str], stop: impl Fn(&Value) -> bool) {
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
                    actions.iter().find(|action| {
                        ["choose_effect", "choose_effect_option"]
                            .contains(&action["type"].as_str().unwrap())
                            && action["key"] == choice["key"]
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
                        && action["player"] != 0
                        && FILLER.contains(&action["space"].as_str().unwrap())
                        && !reserved.contains(&action["space"].as_str().unwrap())
                })
            })
            .unwrap_or_else(|| {
                panic!(
                    "Wine Cellar route stopped: round={}, player={}, pending={}, lifecycle={}",
                    game.observation["round"],
                    game.observation["decision_player"],
                    game.observation["pending"],
                    game.observation["lifecycle"]
                )
            })
            .clone();
        game.apply(command);
    }
    panic!("Wine Cellar route exceeded its continuation bound");
}

fn turn(game: &mut Game, round: u8, used: usize, reserved: &[&str]) {
    drive_until(game, reserved, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == 0
            && settled(view)
            && view["players"][0]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|space| !space.is_null())
                .count()
                == used
            && view["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["type"] == "place" && action["player"] == 0)
    });
}

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn farm(view: &Value) -> Farm {
    serde_json::from_value(view["players"][0]["farm"].clone()).unwrap()
}

fn normal_deal() -> Game {
    let seed = (0..1000)
        .find(|&seed| {
            CoreGame::with_decks(seed, 0, vec![Deck::E, Deck::Cz])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::WineCellar)
        })
        .expect("a normal E/Cz deal contains Wine Cellar");
    let mut game = Game::new_with_decks(seed, "e,cz");
    let owner = game.request(json!({"id":"cellar-owner-hand","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    assert_eq!(owner["result"]["decks"], json!(["cz", "e"]));
    assert!(
        owner["result"]["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(WINE_CELLAR)),
        "seed {seed} did not normally deal Wine Cellar"
    );
    game
}

fn retry_cli(game: &mut Game, args: &[&str]) {
    game.cli_apply_for(0, args);
    let accepted = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, args);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "retry changed the private save"
    );
    game.restart();
}

fn body(view: &Value, subject: &str) -> bool {
    view["lifecycle"]["subject"]["type"] == subject
        && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == WINE_CELLAR
        && view["lifecycle"]["boundary"].is_null()
        && view["lifecycle"]["requires_choice"] == false
}

fn movement_option(view: &Value) -> Option<Value> {
    view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_effect_option"
                && action["player"] == 0
                && action["option"]
                    == json!({"kind":"farm_card_movement",
                        "movement":{"kind":"convert_stable_to_wine_cellar","cell":2}})
        })
        .cloned()
}

fn assert_replay(game: &mut Game) {
    assert!(settled(&game.observation));
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Wine Cellar public replay changed the observation"
    );
}

fn assert_record_effect(game: &mut Game, kind: &str, ability: u8) {
    let record = game.cli(&["record"]);
    let commands: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == kind
                && entry["command"]["effect"]["source_card"] == WINE_CELLAR
                && entry["command"]["effect"]["ability_index"] == ability
        })
        .collect();
    assert_eq!(commands.len(), 1);
    assert_eq!(
        commands[0]["command"]["effect"],
        json!({"kind":"ability","source_card":WINE_CELLAR,"ability_index":ability})
    );
    assert!(commands[0]["command"].get("key").is_none());
    if kind == "choose_effect_option" {
        assert_eq!(
            commands[0]["command"]["option"],
            json!({"kind":"farm_card_movement",
                "movement":{"kind":"convert_stable_to_wine_cellar","cell":2}})
        );
    }
}

fn play_and_convert(game: &mut Game, suffix: &str) -> Value {
    let before = game.observation.clone();
    game.place("starting_player");
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "choose_card"
                    && action["card"] == WINE_CELLAR
                    && action["cost"] == json!({"kind":"resources"})
            })
    );
    retry_cli(
        game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            WINE_CELLAR,
            "--id",
            &format!("cellar-play-{suffix}"),
        ],
    );
    drive_until(game, &[], |view| {
        view["pending"]["next_stage"] == "card_payment_body"
            && view["lifecycle"].is_null()
            && view["timing"].is_null()
    });
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"stone":2})
    );
    assert_eq!(stock(&game.observation, 0, "stone"), 2);
    assert!(!game.owned(WINE_CELLAR));
    retry_cli(
        game,
        &["advance", "--id", &format!("cellar-payment-{suffix}")],
    );
    assert_eq!(stock(&game.observation, 0, "stone"), 0);
    for good in ["wood", "reed", "food"] {
        assert_eq!(stock(&game.observation, 0, good), stock(&before, 0, good));
    }
    assert!(
        game.observation["players"][0]["farm"] == before["players"][0]["farm"],
        "payment changed the stable"
    );
    drive_until(game, &[], |view| {
        view["pending"]["next_stage"] == "card_body"
            && view["lifecycle"].is_null()
            && view["timing"].is_null()
    });
    assert!(!game.owned(WINE_CELLAR));
    retry_cli(
        game,
        &["advance", "--id", &format!("cellar-card-body-{suffix}")],
    );
    drive_until(game, &[], |view| movement_option(view).is_some());
    assert!(game.owned(WINE_CELLAR));
    let plays: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == WINE_CELLAR)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({"stone":2}));
    let activation = plays[0]["operation"]["event_id"].clone();
    let choice = movement_option(&game.observation).unwrap();
    assert_eq!(
        choice["key"],
        json!({"kind":"ability","instance_id":activation,"ability_index":0})
    );
    assert_eq!(
        game.observation["timing"]["operation"]["target"],
        "card-play"
    );
    assert_eq!(
        game.observation["timing"]["operation"]["event_id"],
        activation
    );
    assert_eq!(game.observation["timing"]["boundary"], "after");

    let accepted = fs::read(&game.save).unwrap();
    let mut invalid = choice.clone();
    invalid["option"]["movement"]["cell"] = json!(12);
    let rejected = game.request(json!({"id":format!("cellar-unbuilt-{suffix}"),
        "method":"apply","viewer":0,"command":invalid}));
    assert_eq!(rejected["ok"], false);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "an unbuilt cell changed the save"
    );
    game.restart();
    let choice_id = format!("cellar-convert-{suffix}");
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
            &choice_id,
        ],
    );
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert!(
        saved["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["id"] == choice_id && entry["command"] == choice),
        "the save lost the runtime conversion choice"
    );
    drive_until(game, &[], |view| body(view, "card_farm_movement"));
    let conversion = game.observation["lifecycle"].clone();
    assert_eq!(conversion["operation"]["target"], "wine-cellar-convert");
    assert_eq!(
        conversion["subject"]["movement"],
        choice["option"]["movement"]
    );
    assert_eq!(
        conversion["subject"]["source"],
        json!({"key":choice["key"],
        "source":{"kind":"physical","source":{"card":WINE_CELLAR,"owner":0,"activation_event_id":activation}},"trigger_event_id":activation})
    );
    assert_eq!(conversion["operation"]["parent_event_id"], activation);
    assert!(
        game.observation["players"][0]["farm"] == before["players"][0]["farm"],
        "the stable converted before its Body"
    );
    retry_cli(
        game,
        &[
            "advance",
            "--id",
            &format!("cellar-conversion-body-{suffix}"),
        ],
    );
    drive_until(game, &[], settled);
    let after = farm(&game.observation);
    let cell = CellId::try_from(2_u8).unwrap();
    assert_eq!(after.used_stable_pieces(), 1);
    assert_eq!(after.wine_cellar(), Some(cell));
    assert!(after.stables().is_empty());
    assert!(!after.unused_cells().contains(&cell));
    assert_eq!(after.unused_cells(), farm(&before).unused_cells());
    assert_eq!(after.animal_capacities().len(), 1);
    assert!(matches!(
        after.animal_capacities()[0].pen,
        AnimalPen::House {}
    ));
    assert_eq!(after.score(&Inventory::new()).fenced_stables, 0);
    assert_eq!(
        game.observation["players"][0]["farm"]["stables"],
        json!([2])
    );
    assert_eq!(
        game.observation["players"][0]["farm"]["cells"][2]["kind"],
        "empty"
    );
    assert_eq!(
        game.observation["players"][0]["farm"]["purpose_markers"],
        json!({"2":{"kind":"wine_cellar"}})
    );
    let bodies: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "card_farm_movement"
                && event["result"]["source"]["source"]["source"]["card"] == WINE_CELLAR
        })
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["operation"], conversion["operation"]);
    assert!(
        bodies[0]["result"]["before"] == before["players"][0]["farm"],
        "conversion lost the original farm"
    );
    assert!(
        bodies[0]["result"]["after"] == game.observation["players"][0]["farm"],
        "conversion result differs from the live farm"
    );
    assert_record_effect(game, "choose_effect_option", 0);
    game.restart();
    assert_replay(game);
    activation
}

#[test]
fn wine_cellar_normal_e_cz_deal_pays_converts_and_receives_first_harvest_food_with_retry_undo_replay()
 {
    let mut game = normal_deal();
    let first = ["p5_wood_4", "p5_reed_stone_wood"];
    turn(&mut game, 1, 0, &first);
    game.place("p5_wood_4");
    turn(&mut game, 1, 1, &first);
    assert_eq!(stock(&game.observation, 0, "wood"), 4);
    game.place("p5_reed_stone_wood");
    let second = ["p5_reed_stone_wood", "build_rooms_or_stables"];
    turn(&mut game, 2, 0, &second);
    assert_eq!(stock(&game.observation, 0, "wood"), 5);
    assert_eq!(stock(&game.observation, 0, "stone"), 1);
    game.place("p5_reed_stone_wood");
    turn(&mut game, 2, 1, &second);
    assert_eq!(stock(&game.observation, 0, "wood"), 6);
    assert_eq!(stock(&game.observation, 0, "stone"), 2);
    game.place("build_rooms_or_stables");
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
            "cellar-build-real-stable",
        ],
    );
    let third = ["starting_player", "day_laborer"];
    turn(&mut game, 3, 0, &third);
    assert_eq!(stock(&game.observation, 0, "wood"), 4);
    assert_eq!(stock(&game.observation, 0, "stone"), 2);
    assert_eq!(farm(&game.observation).stables().len(), 1);
    assert_eq!(farm(&game.observation).used_stable_pieces(), 1);
    assert_eq!(
        game.observation["players"][0]["farm"]["stables"],
        json!([2])
    );
    let builds: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "farm_body" && event["farm"]["plan"] == plan)
        .collect();
    assert_eq!(builds.len(), 1);
    assert_eq!(builds[0]["farm"]["cost"], json!({"wood":2}));
    let checkpoint = game.observation.clone();
    let record = game.cli(&["record"]);
    play_and_convert(&mut game, "first");
    retry_cli(
        &mut game,
        &["undo", "--player", "0", "--id", "cellar-undo-play"],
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
        "current_player",
    ] {
        assert!(
            game.observation[field] == checkpoint[field],
            "Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == record,
        "Undo changed the public record"
    );
    assert!(!game.owned(WINE_CELLAR));
    assert_eq!(farm(&game.observation).stables().len(), 1);
    assert_eq!(stock(&game.observation, 0, "stone"), 2);
    assert_replay(&mut game);

    let activation = play_and_convert(&mut game, "final");
    turn(&mut game, 3, 1, &third);
    game.place("day_laborer");
    let fourth = ["day_laborer", "fishing"];
    for (used, space) in [(0, "day_laborer"), (1, "fishing")] {
        turn(&mut game, 4, used, &fourth);
        game.place(space);
    }
    drive_until(&mut game, &[], |view| {
        view["round"] == 4
            && view["timing"]["operation"]["target"] == "harvest-field"
            && view["timing"]["boundary"] == "during"
            && view["timing"]["player"] == 0
            && view["timing"]["choices"].as_array().is_some_and(|choices| {
                choices
                    .iter()
                    .any(|choice| choice["source_card"] == WINE_CELLAR)
            })
    });
    let timing = game.observation["timing"].clone();
    let choices: Vec<_> = timing["choices"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|choice| choice["source_card"] == WINE_CELLAR)
        .collect();
    assert_eq!(choices.len(), 1);
    let key = choices[0]["key"].clone();
    assert_eq!(
        key,
        json!({"kind":"ability","instance_id":activation,"ability_index":1})
    );
    assert_eq!(choices[0]["execution"], "mandatory");
    let before_food: Vec<_> = (0..5)
        .map(|player| stock(&game.observation, player, "food"))
        .collect();
    retry_cli(
        &mut game,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &key.to_string(),
            "--id",
            "cellar-first-harvest-income",
        ],
    );
    drive_until(&mut game, &[], |view| body(view, "ability_receipt"));
    let receipt = game.observation["lifecycle"].clone();
    assert_eq!(receipt["actor"], 0);
    assert_eq!(receipt["operation"]["target"], "goods-receive");
    assert_eq!(
        receipt["operation"]["parent_event_id"],
        timing["operation"]["event_id"]
    );
    assert_eq!(
        receipt["subject"]["source"],
        json!({"key":key,"source":{"kind":"physical","source":{"card":WINE_CELLAR,"owner":0,
        "activation_event_id":activation}},"trigger_event_id":timing["operation"]["event_id"]})
    );
    assert_eq!(receipt["subject"]["from"], json!({"kind":"general_stock"}));
    assert_eq!(receipt["subject"]["goods"], json!({"food":2}));
    for (player, food) in before_food.iter().enumerate() {
        assert_eq!(stock(&game.observation, player, "food"), *food);
    }
    retry_cli(
        &mut game,
        &["advance", "--id", "cellar-first-harvest-receipt-body"],
    );
    assert_eq!(stock(&game.observation, 0, "food"), before_food[0] + 2);
    for (player, food) in before_food.iter().enumerate().skip(1) {
        assert_eq!(stock(&game.observation, player, "food"), *food);
    }
    turn(&mut game, 5, 0, &[]);
    let receipts: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "ability_receipt"
                && event["result"]["source"]["source"]["source"]["card"] == WINE_CELLAR
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["operation"], receipt["operation"]);
    assert_eq!(
        receipts[0]["result"]["source"],
        receipt["subject"]["source"]
    );
    assert_eq!(receipts[0]["result"]["goods"], json!({"food":2}));
    assert_eq!(stock(&game.observation, 0, "food"), before_food[0] + 2 - 4);
    assert_record_effect(&mut game, "choose_effect_option", 0);
    assert_record_effect(&mut game, "choose_effect", 1);
    game.restart();
    assert_replay(&mut game);
}
