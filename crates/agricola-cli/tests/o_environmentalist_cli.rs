#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const ENVIRONMENTALIST: &str = "105008";
const WOOD_CARVER: &str = "101301";
const FIREPLACE: &str = "101001";
const PLAN: [[&str; 2]; 4] = [
    ["forest", "occupation"],
    ["p5_clay_3", "occupation"],
    ["day_laborer", "fishing"],
    ["major_or_minor", "build_rooms_or_stables"],
];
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

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..1800 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let continuation = [
            "advance",
            "finish_timing",
            "choose_effect",
            "finish_action",
            "choose_traveling_players",
        ]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind));
        let command = continuation
            .or_else(|| {
                let round = game.observation["round"].as_u64().unwrap() as usize;
                let reserved = PLAN.get(round - 1).expect("purchase route left its rounds");
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && action["player"] != 0
                        && FILLER_SPACES.contains(&action["space"].as_str().unwrap())
                        && !reserved.contains(&action["space"].as_str().unwrap())
                })
            })
            .unwrap_or_else(|| {
                panic!(
                    "purchase route stopped: round={}, player={}, pending={}, lifecycle={}",
                    game.observation["round"],
                    game.observation["decision_player"],
                    game.observation["pending"],
                    game.observation["lifecycle"]
                )
            })
            .clone();
        game.apply(command);
    }
    panic!("purchase route exceeded its continuation bound");
}

fn turn(game: &mut Game, round: u8, worker: usize) {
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
                == worker
    });
}

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][0]["inventory"][good].as_u64().unwrap_or(0)
}

fn substitute(base: Value) -> Value {
    json!({
        "kind":"resource_substitution", "source":ENVIRONMENTALIST,
        "from":"clay","to":"wood", "base":base
    })
}

fn discounted(base: Value) -> Value {
    json!({"kind":"wood_carver","base":base})
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Environmentalist public replay changed the observation"
    );
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let response = game.request(json!({
        "id":id,"method":"apply","viewer":0,"command":command
    }));
    assert_eq!(response["ok"], false, "{id} unexpectedly accepted");
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "{id} changed the save"
    );
}

fn open_purchase(game: &mut Game) {
    game.place("major_or_minor");
    let choices = game.observation["legal_actions"].as_array().unwrap();
    for cost in [
        json!({"kind":"resources"}),
        substitute(json!({"kind":"resources"})),
        discounted(substitute(json!({"kind":"resources"}))),
    ] {
        assert!(
            choices.iter().any(|action| {
                action["type"] == "choose_card"
                    && action["player"] == 0
                    && action["card"] == FIREPLACE
                    && action["cost"] == cost
            }),
            "Fireplace did not offer cost {cost}"
        );
    }
}

fn purchase(game: &mut Game, cost: Value, payment: Value, suffix: &str) {
    let before = game.observation.clone();
    let action_event_id = before["pending"]["action_event_id"].clone();
    let cost_text = cost.to_string();
    let choice_id = format!("environmentalist-cli-choice-{suffix}");
    let choice = [
        "choose-card",
        "--player",
        "0",
        "--card",
        FIREPLACE,
        "--cost",
        &cost_text,
        "--id",
        &choice_id,
    ];
    game.cli_apply_for(0, &choice);
    assert!(!game.owned(FIREPLACE));
    let selected = fs::read(&game.save).unwrap();
    let save: Value = serde_json::from_slice(&selected).unwrap();
    let saved_choice = save["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == choice_id)
        .unwrap();
    assert_eq!(saved_choice["command"]["cost"], cost);
    game.restart();
    game.cli_apply_for(0, &choice);
    assert!(
        fs::read(&game.save).unwrap() == selected,
        "choice retry changed the save"
    );

    drive_until(game, |view| {
        view["pending"]["next_stage"] == "card_payment_body" && view["lifecycle"].is_null()
    });
    assert_eq!(game.observation["pending"]["card"]["payment"], payment);
    assert_eq!(stock(&game.observation, "wood"), stock(&before, "wood"));
    assert_eq!(stock(&game.observation, "clay"), stock(&before, "clay"));
    game.restart();
    let payment_id = format!("environmentalist-cli-payment-{suffix}");
    let pay = ["advance", "--id", &payment_id];
    game.cli_apply_for(0, &pay);
    for good in ["wood", "clay"] {
        assert_eq!(
            stock(&game.observation, good),
            stock(&before, good) - payment[good].as_u64().unwrap_or(0)
        );
    }
    assert!(!game.owned(FIREPLACE));
    let paid = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &pay);
    assert!(
        fs::read(&game.save).unwrap() == paid,
        "payment retry changed the save"
    );
    game.restart();

    drive_until(game, |view| {
        view["pending"]["next_stage"] == "card_body" && view["lifecycle"].is_null()
    });
    assert!(!game.owned(FIREPLACE));
    let body_id = format!("environmentalist-cli-body-{suffix}");
    let body = ["advance", "--id", &body_id];
    game.cli_apply_for(0, &body);
    assert!(game.owned(FIREPLACE));
    let committed = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &body);
    assert!(
        fs::read(&game.save).unwrap() == committed,
        "Body retry changed the save"
    );
    game.restart();
    game.settle();
    let bodies: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == FIREPLACE)
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["actor"], 0);
    assert_eq!(bodies[0]["operation"]["target"], "card-play");
    assert_eq!(bodies[0]["operation"]["parent_event_id"], action_event_id);
    assert_eq!(bodies[0]["card"]["payment"], payment);
    assert_eq!(bodies[0]["card"]["return_cards"], json!([]));
    assert_eq!(bodies[0]["card"]["result"]["card"], FIREPLACE);
    assert_eq!(bodies[0]["card"]["result"]["returned_cards"], json!([]));
    let payments: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_payment_body" && event["card"]["card"] == FIREPLACE)
        .collect();
    assert_eq!(payments.len(), 1);
    assert_eq!(payments[0]["operation"]["target"], "goods-pay");
    assert_eq!(payments[0]["card"]["payment"], payment);
    assert_eq!(
        payments[0]["operation"]["parent_event_id"],
        bodies[0]["operation"]["event_id"]
    );
    let record = game.cli(&["record"]);
    let decisions: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_card" && entry["command"]["card"] == FIREPLACE
        })
        .collect();
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0]["command"]["cost"], cost);
    assert_replay(game);
}

fn undo(game: &mut Game, before: &Value, record: &Value, suffix: &str) {
    let id = format!("environmentalist-cli-undo-{suffix}");
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", &id]);
    for field in ["players", "cards", "spaces", "trace", "lifecycle_trace"] {
        assert!(
            game.observation[field] == before[field],
            "Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == *record,
        "Undo changed the public record"
    );
    game.restart();
    assert_replay(game);
}

#[test]
fn environmentalist_normal_k_o_deal_purchases_with_optional_substitution_and_wood_carver() {
    let mut game = Game::new_with_decks(105, "k,o");
    for card in [ENVIRONMENTALIST, WOOD_CARVER] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    for (round, worker, space, occupation) in [
        (1, 0, "forest", None),
        (1, 1, "occupation", Some(ENVIRONMENTALIST)),
        (2, 0, "p5_clay_3", None),
        (2, 1, "occupation", Some(WOOD_CARVER)),
        (3, 0, "day_laborer", None),
        (3, 1, "fishing", None),
    ] {
        turn(&mut game, round, worker);
        game.place(space);
        if let Some(card) = occupation {
            let food = stock(&game.observation, "food");
            game.choose_card(card);
            game.settle();
            assert!(game.owned(card));
            let fee = u64::from(card == WOOD_CARVER);
            assert_eq!(stock(&game.observation, "food"), food - fee);
            let activation = game.observation["trace"]
                .as_array()
                .unwrap()
                .iter()
                .find(|event| event["stage"] == "card_body" && event["card"]["card"] == card)
                .unwrap();
            assert_eq!(
                activation["card"]["payment"],
                if fee == 0 {
                    json!({})
                } else {
                    json!({"food":fee})
                }
            );
        }
    }
    turn(&mut game, 4, 0);
    let before = game.observation.clone();
    let record = game.cli(&["record"]);
    assert_eq!(stock(&before, "wood"), 3);
    assert!(stock(&before, "clay") >= 2);
    open_purchase(&mut game);
    for (id, cost) in [
        (
            "unowned-source",
            json!({"kind":"resource_substitution","source":"105004",
            "from":"clay","to":"wood","base":{"kind":"resources"}}),
        ),
        (
            "double-substitution",
            substitute(substitute(json!({"kind":"resources"}))),
        ),
        (
            "double-discount",
            discounted(discounted(substitute(json!({"kind":"resources"})))),
        ),
        (
            "missing-reed",
            json!({"kind":"resource_substitution","source":ENVIRONMENTALIST,
            "from":"reed","to":"wood","base":{"kind":"resources"}}),
        ),
    ] {
        reject(
            &mut game,
            id,
            json!({"type":"choose_card","player":0,
            "card":FIREPLACE,"cost":cost}),
        );
    }
    purchase(
        &mut game,
        json!({"kind":"resources"}),
        json!({"clay":2}),
        "normal",
    );
    undo(&mut game, &before, &record, "normal");
    open_purchase(&mut game);
    purchase(
        &mut game,
        substitute(json!({"kind":"resources"})),
        json!({"clay":1,"wood":1}),
        "substitution",
    );
    undo(&mut game, &before, &record, "substitution");
    open_purchase(&mut game);
    purchase(
        &mut game,
        discounted(substitute(json!({"kind":"resources"}))),
        json!({"clay":1}),
        "discount-outside",
    );
    undo(&mut game, &before, &record, "discount-outside");
    open_purchase(&mut game);
    purchase(
        &mut game,
        substitute(discounted(json!({"kind":"resources"}))),
        json!({"clay":1}),
        "discount-inside",
    );

    turn(&mut game, 4, 1);
    game.place("build_rooms_or_stables");
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_farm"
                && action["plan"] == json!({"type":"build","rooms":[],"stables":[2]})
                && action["wood_carver"].is_null())
    );
    reject(
        &mut game,
        "carver-already-used",
        json!({
            "type":"choose_farm","player":0,
            "plan":{"type":"build","rooms":[],"stables":[2]},
            "wood_carver":{"kind":"stables"}
        }),
    );
    game.restart();
    assert_replay(&mut game);
}
