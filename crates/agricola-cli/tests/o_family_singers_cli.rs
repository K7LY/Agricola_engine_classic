#[allow(dead_code)]
mod support;

use agricola_core::Game as CoreGame;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const SINGERS: &str = "105009";
const FILLER: &[&str] = &[
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "grain_seeds",
    "day_laborer",
    "p5_wood_4",
    "p5_clay_3",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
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
                    "Family Singers route stopped: round={}, player={}, pending={}, lifecycle={}",
                    game.observation["round"],
                    game.observation["decision_player"],
                    game.observation["pending"],
                    game.observation["lifecycle"]
                )
            })
            .clone();
        game.apply(command);
    }
    panic!("Family Singers continuation exceeded its bound");
}

fn turn(game: &mut Game, round: u8, player: usize) {
    drive_until(game, |view| {
        view["round"] == round && view["current_player"] == player && stable(view)
    });
}

fn owner_view(game: &mut Game) -> Value {
    let response = game.request(json!({"id":"singers-owner-view","method":"observe","player":0}));
    assert_eq!(response["ok"], true, "{response}");
    response["result"].clone()
}

fn bodies(view: &Value) -> Vec<&Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "card_worker_placement"
        })
        .collect()
}

fn retry_cli(game: &mut Game, args: &[&str]) {
    game.cli_apply_for(0, args);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, args);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        accepted,
        "retry changed the private save"
    );
    game.restart();
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let before = fs::read(&game.save).unwrap();
    let observation = game.observation.clone();
    let response = game.request(json!({"id":id,"method":"apply","command":command,"viewer":0}));
    assert_eq!(response["ok"], false, "{response}");
    assert_eq!(
        fs::read(&game.save).unwrap(),
        before,
        "rejection changed the private save"
    );
    game.restart();
    assert_eq!(game.observation, observation);
}

fn assert_replay(game: &mut Game) {
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone()),
        "public replay changed the observation at a stable boundary"
    );
}

fn sing(game: &mut Game, worker: usize, id: &str) {
    let worker = worker.to_string();
    retry_cli(
        game,
        &[
            "place-person-on-card",
            "--player",
            "0",
            "--worker",
            &worker,
            "--card",
            SINGERS,
            "--id",
            id,
        ],
    );
}

#[test]
fn family_singers_normal_e_o_deal_preserves_real_turns_source_retry_undo_feeding_and_public_replay()
{
    let seed = (0..1000)
        .find(|&seed| {
            CoreGame::with_decks(seed, 0, vec![Deck::E, Deck::O])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::FamilySingers)
        })
        .expect("a normal E/O deal with Family Singers");
    let mut game = Game::new_with_decks_and_starting_player(seed, "e,o", 0);
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(SINGERS))
    );
    turn(&mut game, 1, 0);
    let food = game.observation["players"][0]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0);
    game.place("occupation");
    game.choose_card(SINGERS);
    drive_until(&mut game, stable);
    let played = owner_view(&mut game);
    assert_eq!(
        played["players"][0]["inventory"]["food"]
            .as_u64()
            .unwrap_or(0),
        food
    );
    let plays: Vec<_> = played["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == SINGERS)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({}));
    let source =
        json!({"card":SINGERS,"owner":0,"event_id":plays[0]["operation"]["event_id"],"round":1});
    let rule_source = json!({"kind":"physical","source":{"card":SINGERS,"owner":0,"activation_event_id":source["event_id"]}});

    turn(&mut game, 1, 0);
    game.place("starting_player");
    drive_until(&mut game, stable);

    turn(&mut game, 2, 0);
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    assert!(
        before["legal_actions"]
            .as_array()
            .unwrap()
            .contains(&json!({
                "type":"place_person_on_card","player":0,"worker":{"kind":"family","index":0},"card":SINGERS
            }))
    );
    sing(&mut game, 0, "singers-open");
    assert_eq!(game.observation["lifecycle"]["boundary"], "before");
    assert_eq!(
        game.observation["lifecycle"]["operation"]["target"],
        "worker-place"
    );
    assert_eq!(
        game.observation["lifecycle"]["subject"],
        json!({
            "type":"card_worker_placement","source":rule_source,"person":{"kind":"family","index":0}
        })
    );
    assert!(bodies(&game.observation).is_empty());
    retry_cli(&mut game, &["advance", "--id", "singers-before"]);
    assert!(game.observation["lifecycle"]["boundary"].is_null());
    assert_eq!(
        game.observation["worker_availability"][0][0]["kind"],
        "available"
    );
    let placement = game.observation["lifecycle"]["operation"].clone();
    retry_cli(&mut game, &["advance", "--id", "singers-body"]);
    assert_eq!(
        game.observation["worker_availability"][0][0],
        json!({"kind":"placed_on_card","source":source})
    );
    assert_eq!(game.observation["lifecycle"]["boundary"], "after");
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert!(
        saved["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["id"] == "singers-open"
                    && entry["command"]
                        == json!({
                            "type":"place_person_on_card","player":0,"worker":{"kind":"family","index":0},"card":SINGERS
                        })
            })
    );
    drive_until(&mut game, stable);
    assert_eq!(game.observation["current_player"], 1);
    let events: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"] == placement)
        .collect();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["boundary"], "before");
    assert!(events[1]["boundary"].is_null());
    assert_eq!(events[2]["boundary"], "after");
    assert_eq!(
        events[1]["result"],
        json!({
            "type":"card_worker_placement","source":rule_source,"person":{"kind":"family","index":0},"bonus_points":1
        })
    );
    assert_eq!(bodies(&game.observation).len(), 1);
    assert_replay(&mut game);

    retry_cli(
        &mut game,
        &["undo", "--player", "0", "--id", "singers-undo"],
    );
    let restored = owner_view(&mut game);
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
        assert_eq!(restored[field], before[field], "Undo changed {field}");
    }
    assert_eq!(game.cli(&["record"]), before_record);
    assert_replay(&mut game);

    sing(&mut game, 0, "singers-final-first");
    drive_until(&mut game, stable);
    assert_eq!(game.observation["current_player"], 1);
    reject(
        &mut game,
        "singers-wrong-owner",
        json!({"type":"place_person_on_card","player":1,"worker":{"kind":"family","index":0},"card":SINGERS}),
    );
    reject(
        &mut game,
        "singers-wrong-turn",
        json!({"type":"place_person_on_card","player":0,"worker":{"kind":"family","index":1},"card":SINGERS}),
    );
    game.place("forest");
    drive_until(&mut game, stable);
    reject(
        &mut game,
        "singers-foreign-undo-barrier",
        json!({"type":"undo","player":0}),
    );
    turn(&mut game, 2, 0);
    assert!(
        !game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "place" && action["worker"] == 0
                    || action["type"] == "place_person_on_card"
                        && action["worker"] == json!({"kind":"family","index":0})
            })
    );
    reject(
        &mut game,
        "singers-repeat-family",
        json!({"type":"place_person_on_card","player":0,"worker":{"kind":"family","index":0},"card":SINGERS}),
    );
    reject(
        &mut game,
        "singers-repeat-on-board",
        json!({"type":"place","player":0,"worker":0,"space":"day_laborer"}),
    );
    sing(&mut game, 1, "singers-final-second");
    drive_until(&mut game, stable);
    assert_eq!(game.observation["current_player"], 1);
    let public = owner_view(&mut game);
    assert_eq!(public["players"][0]["workers"], json!([null, null]));
    assert_eq!(public["players"][0]["guest_workers"], json!([]));
    assert!(
        public["worker_availability"][0]
            .as_array()
            .unwrap()
            .iter()
            .all(|worker| worker["kind"] == "placed_on_card")
    );
    let owner_trace = |view: &Value| {
        view["trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["actor"] == 0)
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(owner_trace(&public), owner_trace(&before));
    let results = bodies(&public);
    assert_eq!(results.len(), 2);
    assert_eq!(
        results
            .iter()
            .map(|event| event["result"]["bonus_points"].as_u64().unwrap())
            .sum::<u64>(),
        2
    );
    let record = game.cli(&["record"]);
    let decisions: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "place_person_on_card")
        .collect();
    assert_eq!(decisions.len(), 2);
    for (index, decision) in decisions.iter().enumerate() {
        assert_eq!(
            decision["command"],
            json!({"type":"place_person_on_card","player":0,"worker":{"kind":"family","index":index},"card":SINGERS})
        );
    }
    assert_replay(&mut game);

    turn(&mut game, 3, 0);
    assert!(
        game.observation["worker_availability"][0]
            .as_array()
            .unwrap()
            .iter()
            .all(|worker| worker["kind"] == "available")
    );
    drive_until(&mut game, |view| {
        view["phase"] == "feeding" && view["feeding"]["player"] == 0
    });
    assert_eq!(game.observation["round"], 4);
    assert_eq!(game.observation["feeding"]["required"], 4);
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    game.restart();
    assert_eq!(bodies(&game.observation).len(), 2);
    assert_replay(&mut game);
}

#[test]
fn family_singers_normal_i_o_guest_uses_a_person_turn_without_consuming_a_family_member() {
    let seed = (0..10000)
        .find(|&seed| {
            let hand = CoreGame::with_decks(seed, 0, vec![Deck::I, Deck::O])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand;
            [CardId::FamilySingers, CardId::Guest]
                .iter()
                .all(|card| hand.contains(card))
        })
        .expect("a normal I/O deal with Family Singers and Guest");
    let mut game = Game::new_with_decks_and_starting_player(seed, "i,o", 0);
    for card in [SINGERS, "101073"] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    turn(&mut game, 1, 0);
    game.place("occupation");
    game.choose_card(SINGERS);
    drive_until(&mut game, stable);
    turn(&mut game, 1, 0);
    game.place("starting_player");
    game.choose_card("101073");
    drive_until(&mut game, stable);
    let played = owner_view(&mut game);
    let source = played["trace"].as_array().unwrap().iter().find(|event| {
        event["stage"] == "card_body" && event["card"]["card"] == SINGERS
    }).map(|event| json!({"kind":"physical","source":{"card":SINGERS,"owner":0,"activation_event_id":event["operation"]["event_id"]}})).unwrap();
    let guest_play = played["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == "101073")
        .unwrap();
    assert_eq!(guest_play["card"]["payment"], json!({"food":2}));
    assert_eq!(
        played["players"][0]["guest_workers"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(played["players"][0]["guest_workers"][0]["round"], 2);

    turn(&mut game, 2, 0);
    let guest = json!({"kind":"guest","index":0});
    let command = json!({"type":"place_person_on_card","player":0,"worker":guest,"card":SINGERS});
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .contains(&command)
    );
    retry_cli(
        &mut game,
        &[
            "place-person-on-card",
            "--player",
            "0",
            "--guest",
            "0",
            "--card",
            SINGERS,
            "--id",
            "singers-actual-guest",
        ],
    );
    assert_eq!(
        game.observation["lifecycle"]["subject"],
        json!({
            "type":"card_worker_placement","source":source,"person":{"kind":"guest","index":0,"round":2}
        })
    );
    drive_until(&mut game, stable);
    assert_eq!(game.observation["current_player"], 1);
    let public = owner_view(&mut game);
    assert_eq!(public["players"][0]["workers"], json!([null, null]));
    assert!(
        public["worker_availability"][0]
            .as_array()
            .unwrap()
            .iter()
            .all(|worker| worker["kind"] == "available")
    );
    let placements = bodies(&public);
    assert_eq!(placements.len(), 1);
    assert_eq!(
        placements[0]["result"],
        json!({
            "type":"card_worker_placement","source":source,"person":{"kind":"guest","index":0,"round":2},"bonus_points":1
        })
    );
    let record = game.cli(&["record"]);
    assert!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["command"] == command)
    );
    game.restart();
    assert_replay(&mut game);
    turn(&mut game, 2, 0);
    reject(&mut game, "singers-guest-used-again", command);
    reject(
        &mut game,
        "singers-guest-used-on-board",
        json!({"type":"place_guest","player":0,"guest":0,"space":"day_laborer"}),
    );
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "place_person_on_card"
                    && action["worker"] == json!({"kind":"family","index":0})
            })
    );
    assert_replay(&mut game);
}
