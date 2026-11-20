#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, CardKind, Prerequisite, Target};
use agricola_core::{Deck, Game as CoreGame};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const OAK: &str = "105024";
const FILLER: &[&str] = &[
    "p5_wood_4",
    "p5_clay_3",
    "reed_bank",
    "clay_pit",
    "fishing",
    "grain_seeds",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
    "forest",
];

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
                    action["type"] == "place" && FILLER.contains(&action["space"].as_str().unwrap())
                })
            })
            .unwrap_or_else(|| {
                panic!(
                    "Oak route stopped: round={}, player={}, pending={}, lifecycle={}",
                    game.observation["round"],
                    game.observation["decision_player"],
                    game.observation["pending"],
                    game.observation["lifecycle"]
                )
            })
            .clone();
        game.apply(command);
    }
    panic!("Oak continuation exceeded its bound");
}

fn stable(view: &Value) -> bool {
    view["phase"] == "work" && view["pending"].is_null() && view["lifecycle"].is_null()
}

fn turn(game: &mut Game, round: u8, player: usize, used: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["current_player"] == player
            && stable(view)
            && view["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|space| !space.is_null())
                .count()
                == used
    });
}

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn owner_view(game: &mut Game) -> Value {
    let response = game.request(json!({"id":"oak-owner","method":"observe","player":0}));
    assert_eq!(response["ok"], true, "{response}");
    response["result"].clone()
}

fn markers(view: &Value) -> &Value {
    let entries = view["cards"]["price_markers"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["card"], OAK);
    assert_eq!(entries[0]["owner"], 0);
    &entries[0]
}

fn body(view: &Value, subject: &str) -> bool {
    view["lifecycle"]["subject"]["type"] == subject
        && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == OAK
        && view["lifecycle"]["boundary"].is_null()
}

fn retry_cli(game: &mut Game, args: &[&str]) {
    game.cli_apply_for(0, args);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, args);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        accepted,
        "retry changed save"
    );
    game.restart();
}

fn assert_replay(game: &mut Game) {
    assert!(stable(&game.observation));
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
}

fn normal_e_o_deal() -> (Game, String) {
    let (seed, occupation) = (0..1000)
        .find_map(|seed| {
            let game = CoreGame::with_decks(seed, 0, vec![Deck::E, Deck::O]).unwrap();
            let hand = game.observe(0).unwrap().cards.hand;
            if !hand.contains(&CardId::StyrianOak) {
                return None;
            }
            hand.into_iter().find_map(|id| {
                let definition = cards::card(id).ok()?;
                (definition.kind == CardKind::Occupation
                    && definition.prerequisite == Prerequisite::None
                    && definition
                        .abilities
                        .iter()
                        .all(|ability| ability.trigger.target != Target::CardPlay))
                .then_some((seed, definition.source_id.to_owned()))
            })
        })
        .expect("a normal E/O deal with Oak and an ordinary occupation");
    let game = Game::new_with_decks(seed, "e,o");
    for card in [OAK, occupation.as_str()] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card)),
            "seed {seed} did not normally deal {card}"
        );
    }
    (game, occupation)
}

#[test]
fn styrian_oak_normal_e_o_deal_preserves_marker_price_payment_receipt_retry_undo_and_replay() {
    let (mut game, occupation) = normal_e_o_deal();
    turn(&mut game, 1, 0, 0);
    game.place("occupation");
    game.choose_card(&occupation);
    turn(&mut game, 1, 0, 1);
    game.place("starting_player");
    game.choose_card(OAK);
    drive_until(&mut game, stable);
    let initial = owner_view(&mut game);
    assert_eq!(stock(&initial, 0, "food"), 2);
    assert_eq!(markers(&initial)["remaining"], 5);
    assert_eq!(markers(&initial)["used"], false);
    let activation = markers(&initial)["activation_event_id"].clone();
    assert_eq!(markers(&game.observation), markers(&initial));
    assert!(
        initial["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .contains(&json!(OAK))
    );
    let plays: Vec<_> = initial["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == OAK)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["operation"]["event_id"], activation);
    assert_eq!(plays[0]["card"]["payment"], json!({}));

    drive_until(&mut game, |view| body(view, "price_marker_return"));
    assert_eq!(game.observation["round"], 2);
    let returning = game.observation["lifecycle"].clone();
    assert_eq!(returning["operation"]["target"], "card-price-marker-return");
    assert_eq!(returning["subject"]["remaining_before"], 5);
    assert_eq!(
        returning["subject"]["source"]["source"]["source"]["activation_event_id"],
        activation
    );
    assert_eq!(returning["subject"]["source"]["key"]["ability_index"], 0);
    assert_eq!(
        returning["operation"]["parent_event_id"],
        returning["subject"]["source"]["trigger_event_id"]
    );
    assert_eq!(markers(&game.observation)["remaining"], 5);
    game.restart();
    retry_cli(&mut game, &["advance", "--id", "oak-return-body"]);
    assert_eq!(markers(&game.observation)["remaining"], 4);
    assert_eq!(markers(&game.observation)["used"], false);
    assert_eq!(stock(&game.observation, 0, "food"), 2);
    turn(&mut game, 2, 0, 0);
    game.place("day_laborer");
    turn(&mut game, 2, 1, 0);
    assert_eq!(stock(&game.observation, 0, "food"), 4);
    game.place("forest");
    drive_until(&mut game, stable);
    assert_eq!(game.observation["current_player"], 2);
    let checkpoint = game.observation.clone();
    let checkpoint_record = game.cli(&["record"]);
    let foreign_wood = stock(&checkpoint, 1, "wood");
    assert!(foreign_wood > 0);
    let before_food = stock(&checkpoint, 0, "food");
    let before_wood = stock(&checkpoint, 0, "wood");
    let key = json!({"kind":"ability","instance_id":activation,"ability_index":1});
    let owner = owner_view(&mut game);
    assert!(owner["legal_actions"].as_array().unwrap().contains(&json!({
        "type":"choose_effect","player":0,"key":key
    })));
    let key_text = key.to_string();
    retry_cli(
        &mut game,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &key_text,
            "--id",
            "oak-buy",
        ],
    );
    assert_eq!(markers(&game.observation)["used"], false);
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let saved_choice = saved["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "oak-buy")
        .unwrap();
    assert_eq!(saved_choice["command"]["key"], key);

    drive_until(&mut game, |view| body(view, "ability_payment"));
    let payment = game.observation["lifecycle"].clone();
    let source = payment["subject"]["source"].clone();
    assert_eq!(
        source["source"]["source"]["activation_event_id"],
        activation
    );
    assert_eq!(source["key"], key);
    assert_eq!(payment["actor"], 0);
    assert_eq!(payment["operation"]["target"], "goods-pay");
    assert_eq!(
        payment["operation"]["parent_event_id"],
        source["trigger_event_id"]
    );
    assert_eq!(payment["subject"]["goods"], json!({"food":4}));
    assert_eq!(stock(&game.observation, 0, "food"), before_food);
    assert_eq!(stock(&game.observation, 0, "wood"), before_wood);
    game.restart();
    retry_cli(&mut game, &["advance", "--id", "oak-payment-body"]);
    assert_eq!(stock(&game.observation, 0, "food"), before_food - 4);
    assert_eq!(stock(&game.observation, 0, "wood"), before_wood);
    assert_eq!(markers(&game.observation)["remaining"], 4);
    assert_eq!(markers(&game.observation)["used"], true);

    drive_until(&mut game, |view| body(view, "ability_receipt"));
    let receipt = game.observation["lifecycle"].clone();
    assert_eq!(receipt["subject"]["source"], source);
    assert_eq!(receipt["subject"]["from"], json!({"kind":"general_stock"}));
    assert_eq!(receipt["subject"]["goods"], json!({"wood":6}));
    assert_eq!(receipt["operation"]["target"], "goods-receive");
    assert_eq!(
        receipt["operation"]["parent_event_id"],
        source["trigger_event_id"]
    );
    assert_eq!(stock(&game.observation, 0, "wood"), before_wood);
    game.restart();
    retry_cli(&mut game, &["advance", "--id", "oak-receive-body"]);
    assert_eq!(stock(&game.observation, 0, "wood"), before_wood + 6);
    drive_until(&mut game, stable);
    assert_eq!(game.observation["current_player"], 2);
    assert_eq!(stock(&game.observation, 1, "wood"), foreign_wood);
    let bodies: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["subject"]["source"]["source"]["source"]["card"] == OAK
        })
        .collect();
    assert_eq!(bodies.len(), 3);
    assert_eq!(bodies[0]["result"]["type"], "price_marker_return");
    assert_eq!(bodies[1]["operation"], payment["operation"]);
    assert_eq!(
        bodies[1]["result"],
        json!({"type":"payment","goods":{"food":4}})
    );
    assert_eq!(bodies[2]["operation"], receipt["operation"]);
    assert_eq!(bodies[2]["result"]["type"], "ability_receipt");
    assert_eq!(bodies[2]["result"]["source"], source);
    assert_eq!(bodies[2]["result"]["from"], json!({"kind":"general_stock"}));
    assert_eq!(bodies[2]["result"]["goods"], json!({"wood":6}));
    let owner = owner_view(&mut game);
    assert!(
        !owner["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| { action["type"] == "choose_effect" && action["key"] == key })
    );
    let record = game.cli(&["record"]);
    let purchases: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_effect"
                && entry["command"]["effect"]["source_card"] == OAK
                && entry["command"]["effect"]["ability_index"] == 1
        })
        .collect();
    assert_eq!(purchases.len(), 1);
    assert_eq!(
        purchases[0]["command"]["effect"],
        json!({"kind":"ability","source_card":OAK,"ability_index":1})
    );
    assert!(purchases[0]["command"].get("key").is_none());
    game.restart();
    assert_replay(&mut game);

    let accepted = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({"id":"oak-foreign-undo","method":"apply","viewer":1,
        "command":{"type":"undo","player":1}}));
    assert_eq!(rejected["ok"], false);
    assert_eq!(
        rejected["error"],
        "only the latest actor's attempt can be undone before another player's choice"
    );
    assert_eq!(fs::read(&game.save).unwrap(), accepted);
    assert_eq!(game.cli(&["record"]), record);
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "oak-undo-purchase"]);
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
        assert_eq!(
            game.observation[field], checkpoint[field],
            "Undo changed {field}"
        );
    }
    assert_eq!(game.cli(&["record"]), checkpoint_record);
    assert_eq!(markers(&game.observation)["remaining"], 4);
    assert_eq!(markers(&game.observation)["used"], false);
    assert_eq!(stock(&game.observation, 0, "food"), before_food);
    assert_eq!(stock(&game.observation, 0, "wood"), before_wood);
    assert_eq!(stock(&game.observation, 1, "wood"), foreign_wood);
    game.restart();
    assert_replay(&mut game);
}
