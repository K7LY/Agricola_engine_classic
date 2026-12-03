#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, Deck, Prerequisite};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use support::Game;

const BAGPIPER: &str = "107008";
const OWNER: usize = 1;
const SPACE: &str = "p5_occupation_or_family_growth";
const FILLER: &[&str] = &[
    "grain_seeds",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_wood_4",
    "p5_clay_3",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn normal_deal() -> (u64, CardId) {
    (0..1024).find_map(|seed| {
        let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::Cz])
            .unwrap().initial_setup_snapshot().unwrap();
        setup.hands[OWNER].contains(&CardId::Bagpiper).then_some(())?;
        let ordinary = setup.hands[2].iter().copied().find(|&card| {
            cards::card(card).is_ok_and(|definition| {
                definition.additional_play_cost.is_empty()
                    && definition.self_before_payment_receipt.is_empty()
                    && definition.abilities.is_empty()
                    && definition.prerequisite == Prerequisite::None
                    && cards::on_play(card, 1).is_ok_and(|effects| effects.is_empty())
                    && cards::metadata(card).kind == cards::CardKind::Occupation
            })
        })?;
        Some((seed, ordinary))
    }).expect("a bounded normal E/Cz deal gives Bagpiper to player one and an ordinary occupation to player two")
}

fn stable(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn summary(view: &Value) -> Value {
    let mut actions = BTreeMap::new();
    for action in view["legal_actions"].as_array().unwrap() {
        *actions.entry(action["type"].as_str().unwrap()).or_insert(0) += 1;
    }
    json!({"round":view["round"],"phase":view["phase"],"current":view["current_player"],"decision":view["decision_player"],
        "pending":{"player":view["pending"]["player"],"space":view["pending"]["space"],"stage":view["pending"]["next_stage"]},
        "lifecycle":{"target":view["lifecycle"]["operation"]["target"],"boundary":view["lifecycle"]["boundary"],"choice":view["lifecycle"]["requires_choice"]},
        "timing":!view["timing"].is_null(),"actions":actions})
}

fn drive_until(game: &mut Game, goal: &str, stop: impl Fn(&Value) -> bool) {
    let mut recent = Vec::new();
    for _ in 0..1200 {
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
            actions.iter().find(|action| {
                action["type"] == "place" && FILLER.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| panic!("Bagpiper route stopped before {goal}: {}", json!(recent)))
        .clone();
        game.apply(command);
    }
    panic!(
        "Bagpiper exceeded the bounded route to {goal}: {}",
        json!(recent)
    );
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn food(view: &Value, player: usize) -> u64 {
    view["players"][player]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0)
}

fn occupants(view: &Value) -> &Value {
    &view["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == SPACE)
        .unwrap()["occupants"]
}

fn retry(game: &mut Game, viewer: usize, args: &[&str]) -> Value {
    let first = game.cli_for(viewer, args);
    let saved = fs::read(&game.save).unwrap();
    assert!(
        game.cli_for(viewer, args) == first,
        "resend changed its response"
    );
    game.cli_apply_for(viewer, args);
    game.restart();
    game.cli_apply_for(viewer, args);
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "restart resend changed the save"
    );
    game.restart();
    first
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before = game.cli_for(OWNER, &["show"]);
    let response = game.request(json!({"id":id,"method":"apply","viewer":OWNER,"command":command}));
    assert_eq!(response["ok"], false, "{id} was accepted");
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "{id} changed the save"
    );
    assert!(
        game.cli_for(OWNER, &["show"]) == before,
        "{id} changed the owner observation"
    );
    game.restart();
}

fn before_bagpiper(seed: u64) -> Game {
    let mut game = Game::new_with_decks_and_starting_player(seed, "e,cz", OWNER);
    let owner = game.cli_for(OWNER, &["show"]);
    assert_eq!(owner["decks"], json!(["cz", "e"]));
    assert!(
        owner["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(BAGPIPER))
    );
    game.place("forest");
    drive_until(
        &mut game,
        "owner's second turn with only family one unplaced",
        |view| {
            view["round"] == 1
                && view["current_player"] == OWNER
                && stable(view)
                && view["players"][OWNER]["workers"] == json!(["forest", null])
        },
    );
    game
}

fn placement_history(view: &Value, count: usize) {
    let placements: Vec<_> = view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "worker_place_body" && event["actor"] == OWNER)
        .collect();
    assert_eq!(placements.len(), count);
    let bag: Vec<_> = placements
        .iter()
        .filter(|event| event["space"] == SPACE)
        .collect();
    assert_eq!(bag.len(), 1);
    assert_eq!(bag[0]["operation"]["target"], "worker-place");
    let action_starts: Vec<_> = view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "action_use_before" && event["actor"] == OWNER)
        .collect();
    assert_eq!(action_starts.len(), count);
    let bag_action: Vec<_> = action_starts
        .iter()
        .filter(|event| {
            event["space"] == SPACE
                && event["work_turn"] == bag[0]["work_turn"]
                && event["operation"]["target"] == "action-use"
        })
        .collect();
    assert_eq!(bag_action.len(), 1);
    assert_eq!(
        bag_action[0]["action_use"]["placement"]["work_placement_ordinal"],
        2
    );
    assert_eq!(
        bag_action[0]["operation"]["parent_event_id"],
        bag[0]["work_turn"]["event_id"]
    );
    assert_eq!(
        bag_action[0]["action_cause"]["work_turn_event_id"],
        bag[0]["work_turn"]["event_id"]
    );
    assert_eq!(
        bag_action[0]["action_cause"]["action_event_id"],
        bag_action[0]["operation"]["event_id"]
    );
    for event in view["trace"].as_array().unwrap().iter().filter(|event| {
        event["actor"] == OWNER
            && event["space"] == SPACE
            && event["work_turn"] == bag[0]["work_turn"]
            && !event["action_use"]["placement"].is_null()
    }) {
        assert_eq!(event["action_use"]["placement"]["last_person"], true);
        assert_eq!(
            event["action_use"]["placement"]["worker"],
            json!({"kind":"family","index":1})
        );
    }
}

fn play_and_return(game: &mut Game, before: &Value, prefix: &str, forgery_checks: bool) {
    game.place(SPACE);
    if forgery_checks {
        reject(
            game,
            "bag-foreign-card-player",
            json!({"type":"choose_card","player":2,"card":BAGPIPER,"cost":{"kind":"resources"}}),
        );
        reject(
            game,
            "bag-forged-card-position",
            json!({"type":"choose_card","player":OWNER,"card":BAGPIPER,"cost":{"kind":"resources"},"position":0}),
        );
    }
    retry(
        game,
        OWNER,
        &[
            "choose-card",
            "--player",
            "1",
            "--card",
            BAGPIPER,
            "--id",
            &format!("{prefix}-choose"),
        ],
    );
    at_stage(game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    retry(game, OWNER, &["advance", "--id", &format!("{prefix}-fee")]);
    assert_eq!(food(&game.observation, OWNER), food(before, OWNER) - 1);
    drive_until(game, "Bagpiper Food2 receipt Body", |view| {
        view["lifecycle"]["boundary"].is_null()
            && view["lifecycle"]["subject"]["type"] == "immediate_card_receipt"
            && view["lifecycle"]["subject"]["card"] == BAGPIPER
    });
    let receipt = game.cli_for(OWNER, &["show"]);
    assert_eq!(receipt["lifecycle"]["subject"]["goods"], json!({"food":2}));
    assert_eq!(
        receipt["lifecycle"]["subject"]["from"],
        json!({"kind":"general_stock"})
    );
    assert_eq!(food(&receipt, OWNER), food(before, OWNER) - 1);
    retry(game, OWNER, &["advance", "--id", &format!("{prefix}-food")]);
    assert_eq!(food(&game.observation, OWNER), food(before, OWNER) + 1);
    drive_until(game, "actual playing family's return Body", |view| {
        view["lifecycle"]["operation"]["target"] == "worker-return"
            && view["lifecycle"]["boundary"].is_null()
    });
    let return_before = game.cli_for(OWNER, &["show"]);
    let body: Vec<_> = return_before["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == BAGPIPER)
        .collect();
    assert_eq!(body.len(), 1);
    assert_eq!(body[0]["card"]["payment"], json!({"food":1}));
    let source = json!({"card":BAGPIPER,"owner":OWNER,"event_id":body[0]["operation"]["event_id"],"round":1});
    let returned = json!({"source":source,"worker":{"kind":"family","index":1},"space":SPACE,"work_turn_event_id":return_before["pending"]["work_turn_event_id"]});
    assert_eq!(
        return_before["lifecycle"]["subject"],
        json!({"type":"playing_worker_return","returned":returned})
    );
    assert_eq!(
        return_before["lifecycle"]["operation"]["parent_event_id"],
        source["event_id"]
    );
    assert_eq!(
        return_before["players"][OWNER]["workers"],
        json!(["forest", SPACE])
    );
    assert_eq!(
        occupants(&return_before),
        &json!([{"player":OWNER,"worker":{"kind":"family","index":1}}])
    );
    assert_eq!(food(&return_before, OWNER), food(before, OWNER) + 1);
    let receipts: Vec<_> = return_before["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "immediate_card_receipt"
                && event["result"]["card"] == BAGPIPER
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["result"]["goods"], json!({"food":2}));
    assert_eq!(
        receipts[0]["result"]["activation_event_id"],
        source["event_id"]
    );
    if forgery_checks {
        for (field, value) in [
            ("player", json!(2)),
            ("worker", json!(0)),
            ("position", json!("forest")),
            (
                "source",
                json!({"card":"107004","owner":OWNER,"event_id":source["event_id"],"round":1}),
            ),
            ("unexpected", json!(true)),
        ] {
            let mut command = json!({"type":"advance"});
            command[field] = value;
            reject(game, &format!("bag-forged-return-{field}"), command);
        }
    }
    retry(
        game,
        OWNER,
        &["advance", "--id", &format!("{prefix}-return")],
    );
    let home = game.cli_for(OWNER, &["show"]);
    assert_eq!(home["players"][OWNER]["workers"], json!(["forest", null]));
    assert_eq!(
        home["worker_availability"][OWNER][1],
        json!({"kind":"returned_this_turn","source":source})
    );
    assert_eq!(occupants(&home), &json!([]));
    assert_eq!(home["current_player"], OWNER);
    assert_eq!(
        home["pending"]["work_turn_event_id"],
        returned["work_turn_event_id"]
    );
    assert!(
        home["trace"] == return_before["trace"],
        "return created a placement, action use or handoff"
    );
    let returns: Vec<_> = home["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "playing_worker_return"
        })
        .collect();
    assert_eq!(returns.len(), 1);
    assert_eq!(returns[0]["result"]["returned"], returned);
    assert_eq!(returns[0]["action_cause"], body[0]["action_cause"]);
    if forgery_checks {
        reject(
            game,
            "bag-returned-family-cannot-place-in-current-turn",
            json!({"type":"place","player":OWNER,"worker":1,"space":"day_laborer"}),
        );
    }
    at_stage(game, "handoff");
    let handoff = game.cli_for(OWNER, &["show"]);
    assert_eq!(handoff["current_player"], OWNER);
    assert_eq!(
        handoff["worker_availability"][OWNER][1]["kind"],
        "returned_this_turn"
    );
    placement_history(&handoff, 2);
    retry(
        game,
        OWNER,
        &["advance", "--id", &format!("{prefix}-handoff")],
    );
    let next = game.cli_for(OWNER, &["show"]);
    assert_eq!(next["current_player"], 2);
    assert!(stable(&next));
    assert_eq!(next["worker_availability"][OWNER][1]["kind"], "available");
    assert_eq!(next["legal_actions"], json!([]));
    assert_eq!(occupants(&next), &json!([]));
    placement_history(&next, 2);
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn assert_replay(game: &mut Game, viewer: usize) {
    let saved = fs::read(&game.save).unwrap();
    let live = game.cli_for(viewer, &["show"]);
    let replay = game.cli_for(viewer, &["replay"]);
    assert!(
        without_undo_ui(replay["observation"].clone()) == without_undo_ui(live),
        "public replay changed viewer {viewer}'s observation"
    );
    let path = game.save.with_file_name("bagpiper-public-record.json");
    fs::write(&path, serde_json::to_vec(&replay["record"]).unwrap()).unwrap();
    assert!(
        game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]) == replay,
        "external replay changed viewer {viewer}'s result"
    );
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "read-only replay changed the save"
    );
}

#[test]
fn bagpiper_normal_e_cz_paid_family_return_vacancy_next_turn_reuse_undo_and_public_replay() {
    let (seed, ordinary) = normal_deal();
    let mut game = before_bagpiper(seed);
    let before = game.cli_for(OWNER, &["show"]);
    let private: Vec<_> = before["cards"]["hand"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card.as_str() != Some(BAGPIPER))
        .cloned()
        .collect();
    let foreign_hand = game.cli_for(0, &["show"])["cards"]["hand"].clone();
    reject(
        &mut game,
        "bag-invalid-family-index",
        json!({"type":"place","player":OWNER,"worker":99,"space":SPACE}),
    );
    play_and_return(&mut game, &before, "bag", true);
    assert_replay(&mut game, OWNER);
    assert_replay(&mut game, 0);
    reject(
        &mut game,
        "bag-must-wait-for-next-own-turn",
        json!({"type":"place","player":OWNER,"worker":1,"space":"day_laborer"}),
    );

    let foreign = game.cli_for(2, &["show"]);
    let replacement = foreign["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "place" && action["space"] == SPACE)
        .unwrap();
    assert_eq!(replacement["worker"], 1);
    retry(
        &mut game,
        2,
        &[
            "place",
            "--player",
            "2",
            "--worker",
            "1",
            "--space",
            SPACE,
            "--id",
            "bag-vacated-space-used",
        ],
    );
    at_stage(&mut game, "action_choice");
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_card"
                && action["card"] == json!(ordinary)
                && action["cost"] == json!({"kind":"resources"}))
    );
    retry(
        &mut game,
        2,
        &[
            "choose-card",
            "--player",
            "2",
            "--card",
            ordinary.source_id(),
            "--id",
            "bag-next-player-occupation",
        ],
    );
    drive_until(
        &mut game,
        "returned family's next own turn after other players",
        |view| view["round"] == 1 && view["current_player"] == OWNER && stable(view),
    );
    let own = game.cli_for(OWNER, &["show"]);
    assert_eq!(own["players"][OWNER]["workers"], json!(["forest", null]));
    assert_eq!(own["worker_availability"][OWNER][1]["kind"], "available");
    assert_eq!(
        occupants(&own),
        &json!([{"player":2,"worker":{"kind":"family","index":1}}])
    );
    assert!(
        own["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|action| action["type"] == "place")
            .all(|action| action["worker"] == 1)
    );
    reject(
        &mut game,
        "bag-still-placed-family-zero",
        json!({"type":"place","player":OWNER,"worker":0,"space":"day_laborer"}),
    );
    retry(
        &mut game,
        OWNER,
        &[
            "place",
            "--player",
            "1",
            "--worker",
            "1",
            "--space",
            "day_laborer",
            "--id",
            "bag-reuse-returned-family",
        ],
    );
    drive_until(
        &mut game,
        "returned family's actual action-use Before",
        |view| {
            view["trace"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|event| event["stage"] == "action_use_before" && event["actor"] == OWNER)
                .count()
                == 3
        },
    );
    let reused = game.cli_for(OWNER, &["show"]);
    assert_eq!(
        reused["players"][OWNER]["workers"],
        json!(["forest", "day_laborer"])
    );
    placement_history(&reused, 3);
    let placements: Vec<_> = reused["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "worker_place_body" && event["actor"] == OWNER)
        .collect();
    let reused_action: Vec<_> = reused["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "action_use_before"
                && event["actor"] == OWNER
                && event["space"] == "day_laborer"
                && event["work_turn"] == placements[2]["work_turn"]
                && event["operation"]["target"] == "action-use"
        })
        .collect();
    assert_eq!(reused_action.len(), 1);
    let placement = &reused_action[0]["action_use"]["placement"];
    assert_eq!(placement["worker"], json!({"kind":"family","index":1}));
    assert_eq!(placement["last_person"], true);
    assert_eq!(placement["work_placement_ordinal"], 3);
    assert_ne!(
        placements[1]["work_turn"]["event_id"],
        placements[2]["work_turn"]["event_id"]
    );
    drive_until(&mut game, "next round's first real decision", |view| {
        view["round"] == 2 && view["phase"] == "work" && stable(view)
    });
    let completed = game.cli_for(OWNER, &["show"]);
    assert_eq!(food(&completed, OWNER), food(&before, OWNER) + 3);
    let completed_reuse: Vec<_> = completed["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "action_use_after"
                && event["actor"] == OWNER
                && event["space"] == "day_laborer"
                && event["work_turn"] == placements[2]["work_turn"]
                && event["operation"]["target"] == "action-use"
        })
        .collect();
    assert_eq!(completed_reuse.len(), 1);
    assert_eq!(
        completed_reuse[0]["action_use"]["placement"],
        reused_action[0]["action_use"]["placement"]
    );
    let observer = game.cli_for(0, &["show"]);
    assert!(
        observer["cards"]["hand"] == foreign_hand,
        "foreign hand changed"
    );
    for card in private {
        assert!(
            !observer.to_string().contains(card.as_str().unwrap()),
            "foreign observation exposed an unplayed hand identity"
        );
    }
    let record = game.cli_for(OWNER, &["record"]);
    let commands = record["commands"].as_array().unwrap();
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry["command"]["type"] == "choose_card"
                && entry["command"]["card"] == BAGPIPER)
            .count(),
        1
    );
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry["command"]["type"] == "place"
                && entry["command"]["player"] == OWNER
                && entry["command"]["worker"] == 1)
            .count(),
        2
    );
    assert!(
        !commands
            .iter()
            .any(|entry| entry["command"]["type"] == "advance"
                || entry["command"].to_string().contains("event_id"))
    );
    assert_replay(&mut game, OWNER);
    assert_replay(&mut game, 0);
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(
        save["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["id"] == "bag-return")
            .count(),
        1
    );
    game.restart();

    let mut undo_game = before_bagpiper(seed);
    let baseline = undo_game.cli_for(OWNER, &["show"]);
    let baseline_record = undo_game.cli_for(OWNER, &["record"]);
    play_and_return(&mut undo_game, &baseline, "undo-bag", false);
    retry(
        &mut undo_game,
        OWNER,
        &["undo", "--player", "1", "--id", "bag-undo-actual-return"],
    );
    let restored = undo_game.cli_for(OWNER, &["show"]);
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
            restored[field] == baseline[field],
            "actual Bagpiper Undo changed {field}"
        );
    }
    assert!(
        undo_game.cli_for(OWNER, &["record"]) == baseline_record,
        "Undo retained Bagpiper decisions"
    );
    assert_replay(&mut undo_game, OWNER);
    assert_replay(&mut undo_game, 0);
}
