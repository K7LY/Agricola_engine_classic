#[allow(dead_code)]
mod support;

use agricola_core::cards::{CardId, Deck};
use agricola_core::farm::Farm;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use support::Game;

const NICHOLAS: &str = "107012";
const OCCUPATION: &str = "p5_occupation_or_family_growth";
const GROWTH: &str = "family_growth_then_minor";
const PLAN: [[&str; 2]; 5] = [
    ["p5_wood_4", "p5_reed_stone_wood"],
    ["p5_reed_stone_wood", "build_rooms_or_stables"],
    ["day_laborer", "fishing"],
    ["day_laborer", "fishing"],
    [GROWTH, OCCUPATION],
];
const FILLER: &[&str] = &[
    "grain_seeds",
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_wood_4",
    "p5_clay_3",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn normal_seed() -> u64 {
    (0..2048)
        .find(|&seed| {
            let setup = agricola_core::Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            setup.hands[0].contains(&CardId::Nicholas) && setup.round_order[4] == GROWTH
        })
        .expect("a bounded normal E/Cz deal has Nicholas and reveals ordinary growth in round five")
}

fn stable(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn farm(view: &Value) -> Farm {
    serde_json::from_value(view["players"][0]["farm"].clone()).unwrap()
}

fn summary(view: &Value) -> Value {
    let mut actions = BTreeMap::new();
    for action in view["legal_actions"].as_array().unwrap() {
        *actions.entry(action["type"].as_str().unwrap()).or_insert(0) += 1;
    }
    json!({"round":view["round"],"phase":view["phase"],"current":view["current_player"],"decision":view["decision_player"],
        "pending":{"space":view["pending"]["space"],"stage":view["pending"]["next_stage"]},
        "lifecycle":{"target":view["lifecycle"]["operation"]["target"],"actor":view["lifecycle"]["actor"],"boundary":view["lifecycle"]["boundary"],"choice":view["lifecycle"]["requires_choice"]},
        "timing":!view["timing"].is_null(),"actions":actions,
        "owner":{"workers":view["players"][0]["workers"],"wood":stock(view,0,"wood"),"reed":stock(view,0,"reed"),"food":stock(view,0,"food")}})
}

fn drive_until(game: &mut Game, goal: &str, stop: impl Fn(&Value) -> bool) {
    let mut recent = Vec::new();
    for _ in 0..4000 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        recent.push(summary(&game.observation));
        if recent.len() > 8 {
            recent.remove(0);
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = [
            "advance",
            "finish_timing",
            "choose_traveling_players",
            "finish_action",
            "choose_family_growth",
        ]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .or_else(|| {
            actions.iter().find(|action| {
                action["type"] == "choose_family_growth_destination"
                    && action["destination"] == "supply"
            })
        })
        .or_else(|| {
            actions
                .iter()
                .filter(|action| action["type"] == "feed")
                .max_by_key(|action| action["food"].as_u64().unwrap())
        })
        .or_else(|| {
            let round = game.observation["round"].as_u64()? as usize;
            let reserved = PLAN.get(round.checked_sub(1)?)?;
            if game.observation["current_player"] == 0 {
                let worker = game.observation["worker_availability"][0]
                    .as_array()?
                    .iter()
                    .position(|worker| worker["kind"] == "available")?;
                let space = reserved.get(worker)?;
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && action["worker"] == worker
                        && action["space"] == *space
                })
            } else {
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && FILLER.contains(&action["space"].as_str().unwrap())
                        && !reserved.contains(&action["space"].as_str().unwrap())
                })
            }
        })
        .unwrap_or_else(|| {
            panic!(
                "Nicholas route unavailable before {goal}: {}",
                json!(recent)
            )
        })
        .clone();
        game.apply(command);
    }
    panic!(
        "Nicholas exceeded its bounded route to {goal}: {}",
        json!(recent)
    );
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn retry(game: &mut Game, args: &[&str]) -> Value {
    let first = game.cli_for(0, args);
    let saved = fs::read(&game.save).unwrap();
    assert!(
        game.cli_for(0, args) == first,
        "resend changed its response"
    );
    game.cli_apply_for(0, args);
    game.restart();
    game.cli_apply_for(0, args);
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "restart resend changed the save"
    );
    game.restart();
    first
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before = game.cli_for(0, &["show"]);
    let response = game.request(json!({"id":id,"method":"apply","viewer":0,"command":command}));
    assert_eq!(response["ok"], false, "{id} was accepted");
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "{id} changed the save"
    );
    assert!(
        game.cli_for(0, &["show"]) == before,
        "{id} changed the owner observation"
    );
    game.restart();
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn replay(game: &mut Game, viewer: usize) {
    let saved = fs::read(&game.save).unwrap();
    let live = game.cli_for(viewer, &["show"]);
    let result = game.cli_for(viewer, &["replay"]);
    assert!(
        without_undo_ui(result["observation"].clone()) == without_undo_ui(live),
        "public replay changed viewer {viewer}'s observation"
    );
    let path = game.save.with_file_name("nicholas-public-record.json");
    fs::write(&path, serde_json::to_vec(&result["record"]).unwrap()).unwrap();
    assert!(
        game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]) == result,
        "external record changed viewer {viewer}'s replay"
    );
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "read-only replay changed the save"
    );
}

fn goods(food: u64, vegetable: u64) -> Value {
    let mut goods = serde_json::Map::new();
    if food > 0 {
        goods.insert("food".into(), json!(food));
    }
    if vegetable > 0 {
        goods.insert("vegetable".into(), json!(vegetable));
    }
    Value::Object(goods)
}

fn assert_original_occupation(view: &Value, played: &Value) {
    assert_eq!(view["pending"]["player"], 0);
    assert_eq!(view["pending"]["space"], OCCUPATION);
    assert_eq!(view["pending"]["card"]["card"], NICHOLAS);
    for field in ["work_turn_event_id", "action_event_id"] {
        assert_eq!(view["pending"][field], played["pending"][field]);
    }
    assert_eq!(
        view["pending"]["action_use"]["placement"],
        played["pending"]["action_use"]["placement"]
    );
    assert!(
        view["trace"] == played["trace"],
        "gift receipt fabricated a placement, action or handoff"
    );
    for player in 0..5 {
        assert!(
            view["players"][player]["workers"] == played["players"][player]["workers"],
            "gift receipt moved a person"
        );
        assert!(
            view["players"][player]["newborns"] == played["players"][player]["newborns"],
            "gift receipt changed a birth marker"
        );
    }
}

fn play_gifts_and_undo(game: &mut Game, gifts: [[u64; 2]; 5], label: &str) {
    let before = game.cli_for(0, &["show"]);
    let record_before = game.cli_for(0, &["record"]);
    let foreign_hand = game.cli_for(1, &["show"])["cards"]["hand"].clone();
    let private: Vec<_> = before["cards"]["hand"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card.as_str() != Some(NICHOLAS))
        .cloned()
        .collect();
    game.place(OCCUPATION);
    reject(
        game,
        &format!("{label}-wrong-actor"),
        json!({"type":"choose_card","player":1,"card":NICHOLAS,"cost":{"kind":"resources"}}),
    );
    reject(
        game,
        &format!("{label}-forged-gifts"),
        json!({"type":"choose_card","player":0,"card":NICHOLAS,"cost":{"kind":"resources"},"gifts":[{"food":99}]}),
    );
    retry(
        game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            NICHOLAS,
            "--id",
            &format!("{label}-choose"),
        ],
    );
    at_stage(game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    retry(game, &["advance", "--id", &format!("{label}-fee")]);
    assert_eq!(
        stock(&game.observation, 0, "food"),
        stock(&before, 0, "food") - 1
    );
    at_stage(game, "card_body");
    let before_body = game.cli_for(0, &["show"]);
    for player in 0..5 {
        assert_eq!(
            stock(&before_body, player, "vegetable"),
            stock(&before, player, "vegetable")
        );
    }
    assert!(before_body["players"][0]["newborns"] == before["players"][0]["newborns"]);
    retry(game, &["advance", "--id", &format!("{label}-card-body")]);
    let played = game.cli_for(0, &["show"]);
    let bodies: Vec<_> = played["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == NICHOLAS)
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["actor"], 0);
    assert_eq!(bodies[0]["operation"]["target"], "card-play");
    let activation = bodies[0]["operation"]["event_id"].clone();
    let cause = bodies[0]["action_cause"].clone();
    assert_eq!(cause["player"], 0);
    assert_eq!(
        cause["work_turn_event_id"],
        played["pending"]["work_turn_event_id"]
    );
    assert_eq!(
        cause["action_event_id"],
        played["pending"]["action_event_id"]
    );
    let mut inventory: [[u64; 2]; 5] = std::array::from_fn(|player| {
        [
            stock(&before, player, "food"),
            stock(&before, player, "vegetable"),
        ]
    });
    inventory[0][0] -= 1;
    for player in 0..5 {
        drive_until(
            game,
            &format!("{label} recipient {player} receipt Body"),
            |view| {
                view["lifecycle"]["boundary"].is_null()
                    && view["lifecycle"]["actor"] == player
                    && view["lifecycle"]["subject"]["type"] == "immediate_card_receipt"
                    && view["lifecycle"]["subject"]["card"] == NICHOLAS
            },
        );
        let receipt = game.cli_for(0, &["show"]);
        assert_eq!(receipt["current_player"], player);
        assert_original_occupation(&receipt, &played);
        assert_eq!(
            receipt["lifecycle"]["subject"]["goods"],
            goods(gifts[player][0], gifts[player][1])
        );
        assert_eq!(
            receipt["lifecycle"]["subject"]["from"],
            json!({"kind":"general_stock"})
        );
        assert_eq!(
            receipt["lifecycle"]["subject"]["activation_event_id"],
            activation
        );
        assert_eq!(
            receipt["lifecycle"]["operation"]["parent_event_id"],
            activation
        );
        for (seat, expected) in inventory.iter().enumerate() {
            assert_eq!(
                [
                    stock(&receipt, seat, "food"),
                    stock(&receipt, seat, "vegetable")
                ],
                *expected
            );
        }
        if player == 0 {
            reject(
                game,
                &format!("{label}-forged-receipt-actor"),
                json!({"type":"advance","player":4}),
            );
            reject(
                game,
                &format!("{label}-forged-receipt-source"),
                json!({"type":"advance","source_card":"107004","goods":{"food":99}}),
            );
        }
        retry(
            game,
            &["advance", "--id", &format!("{label}-receipt-{player}")],
        );
        inventory[player][0] += gifts[player][0];
        inventory[player][1] += gifts[player][1];
        let received = game.cli_for(0, &["show"]);
        assert_original_occupation(&received, &played);
        for (seat, expected) in inventory.iter().enumerate() {
            assert_eq!(
                [
                    stock(&received, seat, "food"),
                    stock(&received, seat, "vegetable")
                ],
                *expected
            );
        }
    }
    drive_until(
        game,
        &format!("{label} original occupation handoff"),
        stable,
    );
    let after = game.cli_for(0, &["show"]);
    assert_eq!(after["current_player"], 1);
    let receipts: Vec<_> = after["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "immediate_card_receipt"
                && event["result"]["card"] == NICHOLAS
        })
        .collect();
    assert_eq!(receipts.len(), 5);
    for (player, gift) in gifts.iter().enumerate() {
        let own: Vec<_> = receipts
            .iter()
            .filter(|event| event["actor"] == player)
            .collect();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0]["result"]["goods"], goods(gift[0], gift[1]));
        assert_eq!(own[0]["result"]["activation_event_id"], activation);
        assert_eq!(own[0]["result"]["from"], json!({"kind":"general_stock"}));
        assert_eq!(own[0]["action_cause"], cause);
        let receive_events: Vec<_> = after["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["operation"] == own[0]["operation"])
            .collect();
        assert_eq!(receive_events.len(), 3);
        assert_eq!(receive_events[0]["boundary"], "before");
        assert!(receive_events[1]["boundary"].is_null());
        assert_eq!(receive_events[2]["boundary"], "after");
    }
    let foreign = game.cli_for(1, &["show"]);
    assert!(
        foreign["cards"]["hand"] == foreign_hand,
        "another player's hand changed"
    );
    for card in private {
        assert!(
            !foreign.to_string().contains(card.as_str().unwrap()),
            "foreign observation exposed a private hand identity"
        );
    }
    let record = game.cli_for(0, &["record"]);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["command"]["type"] == "choose_card"
                && entry["command"]["card"] == NICHOLAS)
            .count(),
        1
    );
    replay(game, 0);
    replay(game, 1);
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    for player in 0..5 {
        assert_eq!(
            save["recovery_commands"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|entry| entry["id"] == format!("{label}-receipt-{player}"))
                .count(),
            1
        );
    }
    retry(
        game,
        &[
            "undo",
            "--player",
            "0",
            "--id",
            &format!("{label}-undo-all-gifts"),
        ],
    );
    let restored = game.cli_for(0, &["show"]);
    for field in [
        "players",
        "worker_availability",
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
            restored[field] == before[field],
            "Undo Nicholas changed {field}"
        );
    }
    assert!(
        game.cli_for(0, &["record"]) == record_before,
        "Undo retained Nicholas decisions"
    );
    replay(game, 0);
    replay(game, 1);
}

#[test]
fn nicholas_normal_e_cz_zero_children_and_actual_newborn_gifts_retry_undo_and_public_replay() {
    let seed = normal_seed();
    let mut early = Game::new_with_decks(seed, "e,cz");
    assert!(
        early.cli_for(0, &["show"])["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(NICHOLAS))
    );
    play_gifts_and_undo(&mut early, [[0, 1]; 5], "nicholas-early");

    let mut grown = Game::new_with_decks(seed, "e,cz");
    drive_until(
        &mut grown,
        "round-two second turn with actual room resources",
        |view| {
            view["round"] == 2
                && view["current_player"] == 0
                && stable(view)
                && !view["players"][0]["workers"][0].is_null()
                && view["players"][0]["workers"][1].is_null()
        },
    );
    let building = grown.cli_for(0, &["show"]);
    assert_eq!(stock(&building, 0, "wood"), 6);
    assert_eq!(stock(&building, 0, "reed"), 2);
    assert_eq!(stock(&building, 0, "stone"), 2);
    grown.place("build_rooms_or_stables");
    assert!(
        grown.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "choose_farm"
                    && action["plan"] == json!({"type":"build","rooms":[2],"stables":[]})
                    && action["room_costs"] == json!([{"kind":"ordinary"}])
            }),
        "the actual collected wood and reed must offer an ordinary room"
    );
    retry(
        &mut grown,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            r#"{"type":"build","rooms":[2],"stables":[]}"#,
            "--room-costs",
            r#"[{"kind":"ordinary"}]"#,
            "--id",
            "nicholas-real-room",
        ],
    );
    at_stage(&mut grown, "payment_body");
    retry(&mut grown, &["advance", "--id", "nicholas-room-payment"]);
    assert_eq!(
        stock(&grown.observation, 0, "wood"),
        stock(&building, 0, "wood") - 5
    );
    assert_eq!(
        stock(&grown.observation, 0, "reed"),
        stock(&building, 0, "reed") - 2
    );
    at_stage(&mut grown, "farm_body");
    assert_eq!(farm(&grown.observation).room_count(), 2);
    retry(&mut grown, &["advance", "--id", "nicholas-room-body"]);
    assert_eq!(farm(&grown.observation).room_count(), 3);
    drive_until(
        &mut grown,
        "round-five first turn with revealed ordinary growth",
        |view| {
            view["round"] == 5
                && view["phase"] == "work"
                && view["current_player"] == 0
                && stable(view)
                && view["players"][0]["workers"][0].is_null()
        },
    );
    assert!(
        grown.observation["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .any(|space| space["id"] == GROWTH)
    );
    grown.place(GROWTH);
    drive_until(&mut grown, "actual ordinary birth Body", |view| {
        view["trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["stage"] == "family_grow_body" && event["actor"] == 0)
    });
    let born = grown.cli_for(0, &["show"]);
    let births: Vec<_> = born["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "family_grow_body")
        .collect();
    assert_eq!(births.len(), 1);
    assert_eq!(births[0]["family"]["newborn_workers"], json!([2]));
    assert_eq!(births[0]["family"]["before_count"], 2);
    assert_eq!(births[0]["family"]["after_count"], 3);
    assert_eq!(
        births[0]["family"]["origin"],
        json!({"kind":"action_space"})
    );
    assert!(births[0]["family"]["reed_hut_admission"].is_null());
    drive_until(
        &mut grown,
        "owner's next turn while newborn remains on growth space",
        |view| {
            view["round"] == 5
                && view["current_player"] == 0
                && stable(view)
                && view["players"][0]["workers"][0] == GROWTH
                && view["players"][0]["workers"][1].is_null()
        },
    );
    let newborn = grown.cli_for(0, &["show"]);
    assert_eq!(newborn["players"][0]["newborns"], json!([2]));
    assert_eq!(newborn["players"][0]["workers"][2], GROWTH);
    for player in 1..5 {
        assert_eq!(
            newborn["players"][player]["workers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(newborn["players"][player]["newborns"], json!([]));
    }
    play_gifts_and_undo(
        &mut grown,
        [[1, 0], [0, 1], [0, 1], [0, 1], [0, 1]],
        "nicholas-newborn",
    );
}
