#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const OPINION_LEADER: &str = "105006";
const ROUND_ONE: [[&str; 2]; 5] = [
    ["occupation", "fishing"],
    ["p5_wood_4", "day_laborer"],
    ["p5_reed_stone_wood", "forest"],
    ["clay_pit", "p5_clay_3"],
    ["reed_bank", "grain_seeds"],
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

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..1800 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = [
            "advance",
            "finish_timing",
            "choose_effect",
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
            let player = game.observation["current_player"].as_u64()? as usize;
            let worker = game.observation["players"][player]["workers"]
                .as_array()?
                .iter()
                .position(Value::is_null)?;
            let desired = if game.observation["round"] == 1 {
                Some(ROUND_ONE[player][worker])
            } else {
                None
            };
            actions.iter().find(|action| {
                action["type"] == "place"
                    && if let Some(space) = desired {
                        action["space"] == space
                    } else {
                        FILLER.contains(&action["space"].as_str().unwrap())
                    }
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Opinion Leader route stopped in round {} for player {}: pending={}, lifecycle={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["lifecycle"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Opinion Leader continuation exceeded its bound");
}

fn turn(game: &mut Game, round: u8, player: usize, used: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == player
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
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
    drive_until(game, |view| {
        view["phase"] == "work" && view["pending"].is_null() && view["lifecycle"].is_null()
    });
}

fn offer(game: &mut Game, round: u8) -> Value {
    drive_until(game, |view| {
        view["timing"]["choices"].as_array().is_some_and(|choices| {
            choices
                .iter()
                .any(|choice| choice["source_card"] == OPINION_LEADER)
        })
    });
    assert_eq!(game.observation["round"], round);
    assert_eq!(game.observation["decision_player"], 0);
    let choice = game.observation["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == OPINION_LEADER)
        .unwrap()
        .clone();
    assert_eq!(choice["execution"], "optional");
    assert_eq!(choice["effect"]["kind"], "claim_action_space");
    let spaces = choice["effect"]["spaces"].as_array().unwrap();
    assert!(spaces.contains(&json!("starting_player")));
    for excluded in ["forest", "clay_pit", "reed_bank", "fishing"] {
        assert!(!spaces.contains(&json!(excluded)));
    }
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| { action["type"] == "finish_timing" && action["player"] == 0 })
    );
    choice
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let before = fs::read(&game.save).unwrap();
    let viewer = command
        .get("player")
        .cloned()
        .unwrap_or_else(|| game.observation["decision_player"].clone());
    let response =
        game.request(json!({"id":id,"method":"apply","viewer":viewer,"command":command}));
    assert!(
        response["ok"] == false,
        "{id}: expected rejection, got status {} and error {}",
        response["ok"],
        response["error"]
    );
    assert!(
        fs::read(&game.save).unwrap() == before,
        "rejected command changed the save"
    );
}

#[track_caller]
fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(replay == live, "Opinion Leader public replay changed state");
}

fn place(game: &mut Game, player: usize, worker: usize, space: &str) {
    game.apply(json!({"type":"place","player":player,"worker":worker,"space":space}));
    game.settle();
}

fn visit(game: &mut Game, player: usize) {
    place(game, player, 0, "starting_player");
    settle(game);
    assert_eq!(game.observation["starting_player"], 1);
}

#[test]
fn normal_e_o_opinion_leader_shares_a_claim_once_per_player_and_preserves_ordinary_minor_rules() {
    let mut game = Game::new_with_decks(10, "e,o");
    let catalog = game.cli(&["catalog"]);
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(OPINION_LEADER))
    );
    game.place("occupation");
    let occupation = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_card" && action["card"] == OPINION_LEADER)
        .unwrap()
        .clone();
    let food_before = game.observation["players"][0]["inventory"]["food"]
        .as_u64()
        .unwrap();
    game.apply(occupation);
    let choice = offer(&mut game, 2);
    let trigger = game.observation["timing"]["operation"]["event_id"].clone();
    assert!(game.owned(OPINION_LEADER));
    let activation = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == OPINION_LEADER)
        .unwrap();
    assert_eq!(activation["card"]["payment"], json!({}));
    assert_eq!(food_before, 2);
    let activation = activation["operation"]["event_id"].clone();
    assert_eq!(choice["source_activation_event_id"], activation);
    assert!(game.observation["action_space_claim"].is_null());

    let command = json!({"type":"choose_effect_option","player":0,"key":choice["key"],
        "option":{"kind":"action_space","space":"starting_player"}});
    let mut wrong = command.clone();
    wrong["player"] = json!(1);
    reject(&mut game, "opinion-wrong-player", wrong);
    let mut wrong = command.clone();
    wrong["key"]["instance_id"] = json!(activation.as_u64().unwrap() + 1);
    reject(&mut game, "opinion-wrong-source", wrong);
    let mut wrong = command.clone();
    wrong["key"]["ability_index"] = json!(99);
    reject(&mut game, "opinion-wrong-ability", wrong);
    for (id, space) in [
        ("opinion-accumulation", "forest"),
        ("opinion-unknown-space", "missing-space"),
    ] {
        let mut wrong = command.clone();
        wrong["option"]["space"] = json!(space);
        reject(&mut game, id, wrong);
    }

    let key = choice["key"].to_string();
    let option = command["option"].to_string();
    let claim_args = [
        "choose-effect-option",
        "--player",
        "0",
        "--key",
        &key,
        "--option",
        &option,
        "--id",
        "opinion-round-two-claim",
    ];
    game.restart();
    game.cli_apply_for(0, &claim_args);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &claim_args);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "claim retry changed the save"
    );
    game.restart();
    drive_until(&mut game, |view| {
        view["lifecycle"]["subject"]["type"] == "action_space_claim"
            && view["lifecycle"]["boundary"].is_null()
    });
    assert!(game.observation["action_space_claim"].is_null());
    let operation = game.observation["lifecycle"]["operation"].clone();
    assert_eq!(operation["target"], "action-space-claim");
    assert_eq!(operation["parent_event_id"], trigger);
    assert_eq!(
        game.observation["lifecycle"]["subject"]["source"]["trigger_event_id"],
        trigger
    );
    assert_eq!(
        game.observation["lifecycle"]["subject"]["source"]["source"]["source"]["activation_event_id"],
        activation
    );
    game.advance();
    let claim = game.observation["action_space_claim"].clone();
    assert_eq!(claim["round"], 2);
    assert_eq!(claim["space"], "starting_player");
    assert_eq!(
        claim["source"],
        json!({"card":OPINION_LEADER,"owner":0,"activation_event_id":activation})
    );
    let body = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["operation"] == operation && event["boundary"].is_null())
        .unwrap();
    assert_eq!(body["result"]["type"], "action_space_claim");
    assert_eq!(body["result"]["claim"], claim);
    assert_eq!(body["operation"]["parent_event_id"], trigger);
    for viewer in 0..5 {
        let public = game.request(json!({"id":format!("opinion-public-claim-{viewer}"),"method":"observe","player":viewer}));
        assert_eq!(public["ok"], true);
        assert_eq!(public["result"]["action_space_claim"], claim);
    }
    turn(&mut game, 2, 0, 0);
    reject(&mut game, "opinion-closed-window", command.clone());
    assert_eq!(game.observation["action_space_claim"], claim);
    place(&mut game, 0, 0, "forest");
    turn(&mut game, 2, 1, 0);
    visit(&mut game, 1);
    turn(&mut game, 2, 2, 0);
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    place(&mut game, 2, 0, "starting_player");
    for card in ["101051", "101043", "101021"] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    let minor = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_card" && action["card"] == "101051")
        .unwrap()
        .clone();
    let card = minor["card"].clone();
    let payment = json!({"wood":1});
    let inventory_before = game.observation["players"][2]["inventory"].clone();
    let fruit_tree = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101043")
        .unwrap();
    assert_eq!(
        fruit_tree["prerequisite"],
        json!({"kind":"occupations","minimum":3})
    );
    assert!(
        game.observation["cards"]["owned"][2]
            .as_array()
            .unwrap()
            .is_empty()
    );
    reject(
        &mut game,
        "opinion-minor-prerequisite",
        json!({"type":"choose_card","player":2,"card":"101043","cost":{"kind":"resources"}}),
    );
    assert_eq!(inventory_before["stone"], 1);
    assert_eq!(inventory_before["clay"].as_u64().unwrap_or(0), 0);
    assert!(
        !game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_card" && action["card"] == "101021")
    );
    reject(
        &mut game,
        "opinion-minor-cost",
        json!({"type":"choose_card","player":2,"card":"101021","cost":{"kind":"resources"}}),
    );
    assert!(
        game.observation["players"][2]["inventory"] == inventory_before,
        "selecting an unaffordable minor spent inventory"
    );
    assert!(
        game.observation["cards"]["owned"][2]
            .as_array()
            .unwrap()
            .is_empty()
    );
    game.cli_apply_for(
        2,
        &["undo", "--player", "2", "--id", "opinion-undo-unpaid-minor"],
    );
    for field in [
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "action_space_claim",
        "starting_player",
    ] {
        assert!(
            game.observation[field] == before[field],
            "unpaid minor Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == before_record,
        "unpaid minor Undo changed the record"
    );
    game.restart();
    place(&mut game, 2, 0, "starting_player");
    game.apply(minor);
    settle(&mut game);
    assert_eq!(game.observation["starting_player"], 1);
    assert!(
        game.observation["cards"]["owned"][2]
            .as_array()
            .unwrap()
            .contains(&card)
    );
    let played = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["stage"] == "card_body" && event["actor"] == 2 && event["card"]["card"] == card
        })
        .unwrap();
    assert_eq!(played["card"]["payment"], payment);
    for (good, amount) in payment.as_object().unwrap() {
        assert_eq!(
            game.observation["players"][2]["inventory"][good]
                .as_u64()
                .unwrap_or(0),
            inventory_before[good].as_u64().unwrap_or(0) - amount.as_u64().unwrap()
        );
    }
    game.restart();
    assert_replay(&mut game);
    game.cli_apply_for(
        2,
        &["undo", "--player", "2", "--id", "opinion-undo-second-user"],
    );
    for field in [
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "action_space_claim",
        "starting_player",
    ] {
        assert!(
            game.observation[field] == before[field],
            "Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == before_record,
        "Undo changed the record"
    );
    game.restart();
    place(&mut game, 2, 0, "starting_player");
    game.apply(json!({"type":"choose_card","player":2,"card":card,"cost":{"kind":"resources"}}));
    settle(&mut game);
    for player in [3, 4] {
        turn(&mut game, 2, player, 0);
        visit(&mut game, player);
    }
    turn(&mut game, 2, 0, 1);
    place(&mut game, 0, 1, "starting_player");
    settle(&mut game);
    assert_eq!(game.observation["starting_player"], 1);
    turn(&mut game, 2, 1, 1);
    reject(
        &mut game,
        "opinion-second-own-visit",
        json!({"type":"place","player":1,"worker":1,"space":"starting_player"}),
    );
    let occupants = game.observation["players"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|player| player["workers"].as_array().unwrap())
        .filter(|space| **space == "starting_player")
        .count();
    assert_eq!(occupants, 5);
    assert_replay(&mut game);

    let next = offer(&mut game, 3);
    assert!(game.observation["action_space_claim"].is_null());
    assert_eq!(next["source_activation_event_id"], activation);
    game.cli_apply_for(
        0,
        &[
            "finish-timing",
            "--player",
            "0",
            "--id",
            "opinion-decline-round-three",
        ],
    );
    turn(&mut game, 3, 1, 0);
    assert!(game.observation["action_space_claim"].is_null());
    assert_eq!(game.observation["round_starting_player"], 1);
    place(&mut game, 1, 0, "forest");
    turn(&mut game, 3, 2, 0);
    place(&mut game, 2, 0, "starting_player");
    settle(&mut game);
    assert_eq!(game.observation["starting_player"], 2);
    turn(&mut game, 3, 3, 0);
    reject(
        &mut game,
        "opinion-expired-claim",
        json!({"type":"place","player":3,"worker":0,"space":"starting_player"}),
    );
    game.restart();
    assert_replay(&mut game);
}
