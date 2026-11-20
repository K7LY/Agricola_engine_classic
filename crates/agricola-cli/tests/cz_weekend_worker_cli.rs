#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, Deck, RoomCostChoice};
use agricola_core::farm::{Farm, HouseMaterial};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use support::{Game, canonical_replay_observation};

const WEEKEND: &str = "107002";
const RENOVATE: &str = "renovate_then_improvement";
const PLAN: [[&str; 2]; 5] = [
    ["p5_occupation_or_family_growth", "p5_clay_3"],
    ["p5_clay_3", "p5_reed_stone_wood"],
    ["p5_reed_stone_wood", "fishing"],
    ["day_laborer", "fishing"],
    [RENOVATE, "day_laborer"],
];
const FILLER: &[&str] = &[
    "grain_seeds",
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_reed_stone_wood",
    "p5_wood_4",
    "p5_clay_3",
    "p5_build_room_or_traveling_players",
];

fn normal_deal() -> Game {
    let seed = (0..1024)
        .find(|&seed| {
            let setup = agricola_core::Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            setup.hands[0].contains(&CardId::WeekendWorker) && setup.round_order[4] == RENOVATE
        })
        .expect("a bounded normal E/Cz deal has Weekend Worker and a round-five renovation");
    let mut game = Game::new_with_decks(seed, "e,cz");
    let owner = game.cli_for(0, &["show"]);
    assert_eq!(owner["decks"], json!(["cz", "e"]));
    assert!(
        owner["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(WEEKEND))
    );
    game
}

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn summary(view: &Value) -> Value {
    let mut actions = BTreeMap::new();
    for action in view["legal_actions"].as_array().unwrap() {
        *actions.entry(action["type"].as_str().unwrap()).or_insert(0) += 1;
    }
    json!({
        "round":view["round"],"phase":view["phase"],"current":view["current_player"],"decision":view["decision_player"],
        "pending":{"player":view["pending"]["player"],"space":view["pending"]["space"],"stage":view["pending"]["next_stage"]},
        "lifecycle":{"target":view["lifecycle"]["operation"]["target"],"boundary":view["lifecycle"]["boundary"],"choice":view["lifecycle"]["requires_choice"]},
        "timing":{"target":view["timing"]["operation"]["target"],"boundary":view["timing"]["boundary"]},"actions":actions
    })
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
            let desired = PLAN.get(round.checked_sub(1)?)?;
            if game.observation["current_player"] == 0 {
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && action["worker"].as_u64().is_some_and(|worker| {
                            worker < 2 && action["space"] == desired[worker as usize]
                        })
                })
            } else {
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && FILLER.contains(&action["space"].as_str().unwrap())
                        && !desired.contains(&action["space"].as_str().unwrap())
                })
            }
        })
        .unwrap_or_else(|| {
            panic!(
                "Weekend Worker route unavailable before {goal}: {}",
                json!(recent)
            )
        })
        .clone();
        game.apply(command);
    }
    panic!(
        "Weekend Worker exceeded the bounded route to {goal}: {}",
        json!(recent)
    );
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][0]["inventory"][good].as_u64().unwrap_or(0)
}

fn farm(view: &Value) -> Farm {
    serde_json::from_value(view["players"][0]["farm"].clone()).unwrap()
}

fn retry(game: &mut Game, args: &[&str]) -> Value {
    let first = game.cli_for(0, args);
    let saved = fs::read(&game.save).unwrap();
    assert!(
        game.cli_for(0, args) == first,
        "resend changed the response"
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

fn choose_farm(game: &mut Game, plan: &Value, room_costs: &Value, id: &str) {
    retry(
        game,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &plan.to_string(),
            "--room-costs",
            &room_costs.to_string(),
            "--id",
            id,
        ],
    );
}

fn effect(view: &Value) -> Option<Value> {
    view["timing"]["choices"]
        .as_array()?
        .iter()
        .find(|choice| choice["source_card"] == WEEKEND)
        .cloned()
}

fn parent_improvement(view: &Value) -> bool {
    view["pending"]["space"] == RENOVATE
        && view["pending"]["next_stage"] == "action_choice"
        && view["lifecycle"].is_null()
        && view["timing"].is_null()
}

fn assert_improvement(game: &mut Game) -> Value {
    let owner = game.cli_for(0, &["show"]);
    assert!(parent_improvement(&owner));
    assert!(
        owner["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_card" && action["card"] == "101001")
    );
    assert!(
        owner["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "finish_action")
    );
    owner
}

fn renovate(game: &mut Game, before: &Value, id: &str) -> Value {
    game.place(RENOVATE);
    choose_farm(
        game,
        &json!({"type":"renovate","route":"next_material"}),
        &json!([]),
        id,
    );
    drive_until(game, "Weekend Worker optional renovation After", |view| {
        effect(view).is_some()
    });
    let owner = game.cli_for(0, &["show"]);
    assert_eq!(farm(&owner).material(), HouseMaterial::Clay);
    assert_eq!(farm(&owner).room_count(), 2);
    assert_eq!(stock(&owner, "clay"), stock(before, "clay") - 2);
    assert_eq!(stock(&owner, "reed"), stock(before, "reed") - 1);
    assert_eq!(stock(&owner, "wood"), stock(before, "wood"));
    assert_eq!(owner["timing"]["operation"]["target"], "house-renovate");
    assert_eq!(owner["timing"]["boundary"], "after");
    let choice = effect(&owner).unwrap();
    assert_eq!(choice["execution"], "optional");
    assert_eq!(choice["effect"]["kind"], "grant_action");
    assert_eq!(
        choice["effect"]["action"],
        json!({"kind":"build_room_after_renovation","from":"wood","to":"clay"})
    );
    let payments: Vec<_> = owner["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "payment_body" && event["farm"]["plan"]["type"] == "renovate"
        })
        .collect();
    assert_eq!(payments.len(), 1);
    assert_eq!(payments[0]["farm"]["cost"], json!({"clay":2,"reed":1}));
    choice
}

fn assert_replay(game: &mut Game, viewer: usize) {
    let saved = fs::read(&game.save).unwrap();
    let live = game.cli_for(viewer, &["show"]);
    let replay = game.cli_for(viewer, &["replay"]);
    assert!(
        canonical_replay_observation(replay["observation"].clone())
            == canonical_replay_observation(live),
        "public replay changed viewer {viewer}'s observation"
    );
    let path = game.save.with_file_name("weekend-public-record.json");
    fs::write(&path, serde_json::to_vec(&replay["record"]).unwrap()).unwrap();
    let external = game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]);
    assert!(
        external == replay,
        "external record changed viewer {viewer}'s replay"
    );
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "replay changed the save"
    );
}

fn undo(game: &mut Game, before: &Value, record: &Value, id: &str) {
    retry(game, &["undo", "--player", "0", "--id", id]);
    let restored = game.cli_for(0, &["show"]);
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
        assert!(restored[field] == before[field], "Undo changed {field}");
    }
    assert!(
        game.cli_for(0, &["record"]) == *record,
        "Undo retained abandoned decisions"
    );
    assert_replay(game, 0);
}

#[test]
fn weekend_worker_normal_e_cz_paid_occupation_real_renovation_single_room_decline_retry_undo_and_replay()
 {
    let mut game = normal_deal();
    let opening = game.cli_for(0, &["show"]);
    let private_hand: Vec<_> = opening["cards"]["hand"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card.as_str() != Some(WEEKEND))
        .cloned()
        .collect();
    let foreign_hand = game.cli_for(1, &["show"])["cards"]["hand"].clone();
    game.place("p5_occupation_or_family_growth");
    retry(
        &mut game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            WEEKEND,
            "--id",
            "weekend-play",
        ],
    );
    at_stage(&mut game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    retry(
        &mut game,
        &["advance", "--id", "weekend-normal-occupation-fee"],
    );
    assert_eq!(
        stock(&game.observation, "food"),
        stock(&opening, "food") - 1
    );
    drive_until(
        &mut game,
        "round-five first turn with actual materials",
        |view| {
            view["round"] == 5
                && view["phase"] == "work"
                && view["current_player"] == 0
                && settled(view)
                && view["players"][0]["workers"][0].is_null()
        },
    );
    let before = game.cli_for(0, &["show"]);
    let record_before = game.cli_for(0, &["record"]);
    assert_eq!(farm(&before).material(), HouseMaterial::Wood);
    assert_eq!(farm(&before).room_count(), 2);
    assert!(
        stock(&before, "wood") >= 1 && stock(&before, "clay") >= 4 && stock(&before, "reed") >= 2
    );
    assert!(
        before["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .any(|space| space["id"] == RENOVATE)
    );
    assert_eq!(
        serde_json::to_value(
            cards::quote_room_cost(
                HouseMaterial::Clay,
                RoomCostChoice::Ordinary,
                &[CardId::WeekendWorker]
            )
            .unwrap()
        )
        .unwrap(),
        json!({"clay":5,"reed":2})
    );

    renovate(&mut game, &before, "weekend-renovate-decline");
    retry(
        &mut game,
        &[
            "finish-timing",
            "--player",
            "0",
            "--id",
            "weekend-decline-room",
        ],
    );
    drive_until(
        &mut game,
        "parent improvement after declining room",
        parent_improvement,
    );
    let declined = assert_improvement(&mut game);
    assert_eq!(farm(&declined).material(), HouseMaterial::Clay);
    assert_eq!(farm(&declined).room_count(), 2);
    assert_eq!(stock(&declined, "clay"), stock(&before, "clay") - 2);
    assert_eq!(stock(&declined, "reed"), stock(&before, "reed") - 1);
    assert_eq!(stock(&declined, "wood"), stock(&before, "wood"));
    retry(
        &mut game,
        &[
            "finish-action",
            "--player",
            "0",
            "--id",
            "weekend-finish-declined-parent",
        ],
    );
    drive_until(&mut game, "declined renovation handoff", settled);
    assert_replay(&mut game, 0);
    assert_replay(&mut game, 1);
    undo(
        &mut game,
        &before,
        &record_before,
        "weekend-undo-declined-renovation",
    );

    let choice = renovate(&mut game, &before, "weekend-renovate-build");
    let activation: Vec<_> = before["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == WEEKEND)
        .collect();
    assert_eq!(activation.len(), 1);
    assert_eq!(
        choice["source_activation_event_id"],
        activation[0]["operation"]["event_id"]
    );
    reject(
        &mut game,
        "weekend-wrong-effect-player",
        json!({"type":"choose_effect","player":1,"key":choice["key"]}),
    );
    let mut wrong_key = choice["key"].clone();
    wrong_key["instance_id"] = json!(wrong_key["instance_id"].as_u64().unwrap() + 1);
    reject(
        &mut game,
        "weekend-wrong-effect-source",
        json!({"type":"choose_effect","player":0,"key":wrong_key}),
    );
    retry(
        &mut game,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &choice["key"].to_string(),
            "--id",
            "weekend-room-grant",
        ],
    );
    drive_until(&mut game, "one-room farm grant", |view| {
        view["pending"]["space"] == "farm_grant"
            && view["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["type"] == "choose_farm")
    });
    let granted = game.cli_for(0, &["show"]);
    let builds: Vec<_> = granted["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["type"] == "choose_farm")
        .collect();
    assert!(!builds.is_empty());
    for build in &builds {
        assert_eq!(build["plan"]["type"], "build");
        assert_eq!(build["plan"]["rooms"].as_array().unwrap().len(), 1);
        assert_eq!(build["plan"]["stables"], json!([]));
        assert_eq!(build["room_costs"], json!([{"kind":"ordinary"}]));
    }
    let room = json!({"type":"build","rooms":[2],"stables":[]});
    let ordinary = json!([{"kind":"ordinary"}]);
    let command = json!({"type":"choose_farm","player":0,"plan":room,"room_costs":ordinary});
    assert!(
        builds
            .iter()
            .any(|build| build["plan"] == room && build["room_costs"] == ordinary)
    );
    for (label, plan) in [
        (
            "two-rooms",
            json!({"type":"build","rooms":[2,6],"stables":[]}),
        ),
        (
            "room-and-stable",
            json!({"type":"build","rooms":[2],"stables":[6]}),
        ),
        (
            "stable-only",
            json!({"type":"build","rooms":[],"stables":[2]}),
        ),
        (
            "wrong-material",
            json!({"type":"build","rooms":[2],"stables":[],"material":"wood"}),
        ),
    ] {
        let mut invalid = command.clone();
        invalid["plan"] = plan;
        reject(&mut game, &format!("weekend-{label}"), invalid);
    }
    let mut invalid = command.clone();
    invalid["player"] = json!(1);
    reject(&mut game, "weekend-wrong-builder", invalid);
    let mut invalid = command.clone();
    invalid["room_costs"] = json!([{"kind":"card","card":CardId::ClaySupports}]);
    reject(&mut game, "weekend-unowned-room-cost", invalid);
    let mut invalid = command.clone();
    invalid["room_costs"] = json!([]);
    reject(&mut game, "weekend-missing-room-cost", invalid);
    let mut invalid = command.clone();
    invalid["source_card"] = json!("107004");
    reject(&mut game, "weekend-forged-room-source", invalid);

    choose_farm(&mut game, &room, &ordinary, "weekend-build-one-room");
    at_stage(&mut game, "payment_body");
    let before_payment = game.cli_for(0, &["show"]);
    assert_eq!(farm(&before_payment).room_count(), 2);
    for good in ["wood", "clay", "reed"] {
        assert_eq!(stock(&before_payment, good), stock(&granted, good));
    }
    let room_before: Vec<_> = before_payment["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "farm_before" && event["operation"]["target"] == "room-build"
        })
        .collect();
    assert_eq!(room_before.len(), 1);
    assert_eq!(
        room_before[0]["farm"]["cost"],
        json!({"wood":1,"clay":2,"reed":1})
    );
    retry(&mut game, &["advance", "--id", "weekend-room-payment"]);
    assert_eq!(
        stock(&game.observation, "wood"),
        stock(&granted, "wood") - 1
    );
    assert_eq!(
        stock(&game.observation, "clay"),
        stock(&granted, "clay") - 2
    );
    assert_eq!(
        stock(&game.observation, "reed"),
        stock(&granted, "reed") - 1
    );
    assert_eq!(farm(&game.observation).room_count(), 2);
    drive_until(
        &mut game,
        "parent improvement after successful room",
        parent_improvement,
    );
    let built = assert_improvement(&mut game);
    assert_eq!(farm(&built).material(), HouseMaterial::Clay);
    assert_eq!(farm(&built).room_count(), 3);
    assert_eq!(
        built["players"][0]["farm"]["cells"][2],
        json!({"kind":"room"})
    );
    assert_eq!(built["players"][0]["farm"]["stables"], json!([]));
    let room_payments: Vec<_> = built["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "payment_body" && event["farm"]["plan"] == room)
        .collect();
    assert_eq!(room_payments.len(), 1);
    assert_eq!(
        room_payments[0]["farm"]["cost"],
        json!({"wood":1,"clay":2,"reed":1})
    );
    let room_bodies: Vec<_> = built["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "farm_body" && event["operation"]["target"] == "room-build"
        })
        .collect();
    assert_eq!(room_bodies.len(), 1);
    reject(&mut game, "weekend-one-room-opportunity-consumed", command);
    retry(
        &mut game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            "101001",
            "--id",
            "weekend-parent-fireplace",
        ],
    );
    drive_until(&mut game, "room and parent improvement handoff", settled);
    let final_view = game.cli_for(0, &["show"]);
    assert_eq!(farm(&final_view).room_count(), 3);
    assert_eq!(farm(&final_view).material(), HouseMaterial::Clay);
    assert!(
        final_view["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .contains(&json!("101001"))
    );
    assert_eq!(stock(&final_view, "clay"), stock(&before, "clay") - 6);
    assert_eq!(stock(&final_view, "reed"), stock(&before, "reed") - 2);
    assert_eq!(stock(&final_view, "wood"), stock(&before, "wood") - 1);
    assert_eq!(final_view["current_player"], 1);
    let foreign = game.cli_for(1, &["show"]);
    assert_eq!(foreign["cards"]["hand"], foreign_hand);
    for card in private_hand {
        assert!(
            !foreign.to_string().contains(card.as_str().unwrap()),
            "foreign observation exposed an unplayed hand card"
        );
    }
    let record = game.cli_for(0, &["record"]);
    let effects: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_effect"
                && entry["command"]["effect"]["source_card"] == WEEKEND
        })
        .collect();
    assert_eq!(effects.len(), 1);
    assert_eq!(
        effects[0]["command"]["effect"],
        json!({"kind":"ability","source_card":WEEKEND,"ability_index":0})
    );
    assert!(!effects[0]["command"].to_string().contains("instance_id"));
    assert!(!effects[0]["command"].to_string().contains("event_id"));
    let builds: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_farm" && entry["command"]["plan"] == room
        })
        .collect();
    assert_eq!(builds.len(), 1);
    assert_eq!(builds[0]["command"]["room_costs"], ordinary);
    assert_replay(&mut game, 0);
    assert_replay(&mut game, 1);
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(
        save["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["id"] == "weekend-room-payment")
            .count(),
        1
    );
    game.restart();
    undo(
        &mut game,
        &before,
        &record_before,
        "weekend-undo-room-and-renovation",
    );
}
