mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const RESOURCE_SPACES: &[&str] = &[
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

impl Game {
    fn drive_until(&mut self, plan: &[[&str; 2]], stop: impl Fn(&Value) -> bool) {
        for _ in 0..1800 {
            self.observe_decision();
            if stop(&self.observation) {
                return;
            }
            let actions = self.observation["legal_actions"].as_array().unwrap();
            let command = if let Some(choice) = actions.iter().find(|action| {
                action["type"] == "choose_delayed_guest" && action["use_guest"] == true
            }) {
                choice.clone()
            } else if let Some(advance) = actions.iter().find(|action| action["type"] == "advance")
            {
                advance.clone()
            } else if let Some(effect) = actions.iter().find(|action| {
                matches!(
                    action["type"].as_str(),
                    Some("choose_effect" | "finish_timing" | "finish_action")
                )
            }) {
                effect.clone()
            } else if let Some(travel) = actions
                .iter()
                .find(|action| action["type"] == "choose_traveling_players")
            {
                travel.clone()
            } else if let Some(feed) = actions
                .iter()
                .filter(|action| action["type"] == "feed")
                .max_by_key(|action| action["food"].as_u64().unwrap())
            {
                feed.clone()
            } else {
                let round = self.observation["round"].as_u64().unwrap() as usize;
                let desired = plan.get(round - 1).expect("round outside test plan");
                if self.observation["current_player"] == 0 {
                    let worker = self.observation["players"][0]["workers"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .position(Value::is_null)
                        .expect("player zero has no unused worker");
                    actions
                            .iter()
                            .find(|action| {
                                action["type"] == "place"
                                    && action["worker"] == worker
                                    && action["space"] == desired[worker]
                            })
                            .unwrap_or_else(|| panic!("player zero planned placement {desired:?} is unavailable in round {round}: {actions:?}"))
                            .clone()
                } else {
                    actions
                        .iter()
                        .find(|action| {
                            action["type"] == "place"
                                && RESOURCE_SPACES.contains(&action["space"].as_str().unwrap())
                                && !desired.contains(&action["space"].as_str().unwrap())
                        })
                        .expect("filler player has no legal resource space")
                        .clone()
                }
            };
            self.apply(command);
        }
        panic!(
            "test route did not reach its destination: round={}, phase={}, pending={}, lifecycle={}",
            self.observation["round"],
            self.observation["phase"],
            self.observation["pending"],
            self.observation["lifecycle"]
        );
    }
}

fn second_turn(observation: &Value, round: u8) -> bool {
    observation["round"] == round
        && observation["current_player"] == 0
        && observation["pending"].is_null()
        && observation["lifecycle"].is_null()
        && !observation["players"][0]["workers"][0].is_null()
        && observation["players"][0]["workers"][1].is_null()
}

fn inventory(observation: &Value, good: &str) -> u64 {
    observation["players"][0]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

#[test]
fn madonna_statue_cli_cost_returns_both_cards_and_persists_cancelled_receipts() {
    let plan = [
        ["p5_reed_stone_wood", "starting_player"],
        ["p5_reed_stone_wood", "day_laborer"],
        ["p5_reed_stone_wood", "day_laborer"],
        ["major_or_minor", "starting_player"],
    ];
    let mut game = Game::new_with_seed(666);
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("starting_player");
    game.choose_card("101012");
    game.settle();
    assert!(game.owned("101012"));
    game.drive_until(&plan, |view| {
        view["round"] == 4
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    game.place("major_or_minor");
    game.choose_card("101010");
    game.settle();
    game.drive_until(&plan, |view| second_turn(view, 4));
    game.place("starting_player");
    game.cli_apply_for(
        0,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            "101038",
            "--cost",
            r#"{"kind":"return_improvements","cards":["101010","101012"]}"#,
            "--id",
            "madonna-two-returns",
        ],
    );
    game.restart();
    game.settle();
    assert!(game.owned("101038"));
    assert!(!game.owned("101010"));
    assert!(!game.owned("101012"));
    assert!(
        game.observation["cards"]["major_supply"]
            .as_array()
            .unwrap()
            .contains(&json!("101010"))
    );
    let body = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == "101038")
        .unwrap();
    assert_eq!(body["card"]["return_cards"], json!(["101010", "101012"]));
    assert_eq!(
        body["card"]["result"]["returned_cards"],
        json!(["101010", "101012"])
    );
    let reservations = game.observation["cards"]["reservations"]
        .as_array()
        .unwrap();
    assert_eq!(
        reservations
            .iter()
            .filter(|receipt| receipt["source"] == "101010" && receipt["status"] == "cancelled")
            .count(),
        5
    );
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(save["format"], "agricola-cli-v239");
    let saved_choice = save["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "madonna-two-returns")
        .unwrap();
    assert_eq!(
        saved_choice["command"]["cost"],
        json!({"kind":"return_improvements","cards":["101010","101012"]})
    );
}

#[test]
fn immediate_card_choice_restarts_retries_records_and_replays_before_passing_left() {
    let mut game = Game::new_with_seed(4);
    let initial = game.observation.clone();
    let initial_record = game.cli(&["record"]);
    let player_zero_hand = initial["cards"]["hand_counts"][0].as_u64().unwrap();
    let player_one_hand = initial["cards"]["hand_counts"][1].as_u64().unwrap();
    let clay_before = inventory(&initial, "clay");

    game.place("starting_player");
    game.choose_card("101016");
    game.settle();
    assert_eq!(
        game.observation["immediate_card_choice"]["source_card"],
        "101016"
    );
    assert_eq!(
        game.observation["pending"]["next_stage"],
        "card_disposition"
    );
    assert!(game.owned("101016"));
    assert_eq!(game.observation["cards"]["hand_counts"][1], player_one_hand);
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["type"] == "choose_immediate_card_effect")
    );

    game.restart();
    let clay_choice = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["option"]["goods"]["clay"] == 1)
        .unwrap()
        .clone();
    let option = serde_json::to_string(&clay_choice["option"]).unwrap();
    let command = [
        "choose-immediate-card-effect",
        "--player",
        "0",
        "--source-card",
        "101016",
        "--option",
        &option,
        "--id",
        "building-material-clay",
    ];
    game.cli_apply_for(0, &command);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &command);
    assert_eq!(fs::read(&game.save).unwrap(), accepted);
    game.settle();

    assert_eq!(inventory(&game.observation, "clay"), clay_before + 1);
    assert!(!game.owned("101016"));
    assert_eq!(
        game.observation["cards"]["hand_counts"][0],
        player_zero_hand - 1
    );
    assert_eq!(
        game.observation["cards"]["hand_counts"][1],
        player_one_hand + 1
    );

    let record = game.cli(&["record"]);
    let choice = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["command"]["type"] == "choose_immediate_card_effect")
        .unwrap();
    assert_eq!(choice["command"]["source_card"], "101016");
    assert_eq!(choice["command"]["option"]["goods"]["clay"], 1);
    assert!(choice["command"].get("key").is_none());
    assert!(choice["command"].get("activation_event_id").is_none());
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );

    game.apply(json!({"type":"undo","player":0}));
    assert_eq!(game.observation["players"], initial["players"]);
    assert_eq!(game.observation["cards"], initial["cards"]);
    assert_eq!(game.cli(&["record"]), initial_record);
}

#[test]
fn pottery_payment_activation_undo_and_harvest_conversion_survive_restart() {
    let plan = [
        ["p5_clay_3", "p5_reed_stone_wood"],
        ["p5_reed_stone_wood", "major_or_minor"],
        ["p5_clay_3", "day_laborer"],
        ["day_laborer", "fishing"],
    ];
    let mut game = Game::new();
    game.drive_until(&plan, |observation| second_turn(observation, 2));
    let before = game.observation.clone();
    let prior_record = game.cli(&["record"]);
    game.place("major_or_minor");
    game.choose_card("101008");
    for _ in 0..12 {
        if game.observation["pending"]["next_stage"] == "card_payment_body" {
            break;
        }
        assert!(!game.owned("101008"));
        game.advance();
    }
    assert_eq!(
        game.observation["pending"]["next_stage"],
        "card_payment_body"
    );
    assert_eq!(inventory(&game.observation, "clay"), 3);
    assert_eq!(inventory(&game.observation, "stone"), 2);
    game.advance();
    assert_eq!(inventory(&game.observation, "clay"), 1);
    assert_eq!(inventory(&game.observation, "stone"), 0);
    assert!(!game.owned("101008"));
    game.restart();
    for _ in 0..8 {
        if game.observation["pending"]["next_stage"] == "card_body" {
            break;
        }
        game.advance();
    }
    assert_eq!(game.observation["pending"]["next_stage"], "card_body");
    assert!(!game.owned("101008"));
    game.advance();
    assert!(game.owned("101008"));
    game.settle();
    game.apply(json!({"type":"undo","player":0}));
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.cli(&["record"]), prior_record);
    game.place("major_or_minor");
    game.cli_apply_for(
        0,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            "101008",
            "--id",
            "buy-pottery-again",
        ],
    );
    game.settle();
    game.drive_until(&plan, |observation| {
        observation["round"] == 4 && observation["feeding"]["player"] == 0
    });
    let before_conversion = game.observation.clone();
    game.cli_apply_for(
        0,
        &[
            "convert-card",
            "--player",
            "0",
            "--card",
            "101008",
            "--recipe-index",
            "0",
            "--units",
            "1",
            "--id",
            "pottery-conversion",
        ],
    );
    game.settle();
    assert_eq!(
        inventory(&game.observation, "clay") + 1,
        inventory(&before_conversion, "clay")
    );
    assert_eq!(
        inventory(&game.observation, "food"),
        inventory(&before_conversion, "food") + 2
    );
    assert!(
        inventory(&game.observation, "clay") > 0,
        "rejection must exercise the per-harvest limit, not empty stock"
    );
    let repeated = game.request(json!({"id":"repeat-pottery","method":"apply","command":{"type":"convert_card","player":0,"card":"101008","recipe_index":0,"units":1}}));
    assert_eq!(
        repeated["ok"], false,
        "once-per-harvest limit must survive resolution"
    );
    game.restart();
    let replay = game.cli(&["replay"]);
    assert_eq!(
        replay["observation"]["players"],
        game.observation["players"]
    );
    assert_eq!(
        replay["observation"]["cards"]["owned"],
        game.observation["cards"]["owned"]
    );
    // The surviving record reallocates event IDs after the cancelled purchase.
    // Compare conversion use by its card and amount rather than those IDs.
    let usage = |observation: &Value| -> Vec<Value> {
        observation["cards"]["conversion_usage"].as_array().unwrap().iter().map(|entry| {
            json!({"card":entry["source"]["source"]["card"], "scope":entry["scope"], "used_input":entry["used_input"]})
        }).collect()
    };
    assert_eq!(usage(&replay["observation"]), usage(&game.observation));
}

#[test]
fn legacy_card_animal_compatibility_cli_rejects_overlap_without_writing() {
    fn raw(save: &std::path::Path, args: &[&str], success: bool) -> Value {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_agricola"))
            .arg("--save")
            .arg(save)
            .args(args)
            .output()
            .unwrap();
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), success, "{response}");
        assert_eq!(response["ok"], success, "{response}");
        response
    }
    let plan = [
        ["p5_wood_4", "occupation"],
        ["day_laborer", "starting_player"],
        ["day_laborer", "starting_player"],
    ];
    let mut game = Game::new_with_decks(7, "e");
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("101211");
    game.settle();
    game.drive_until(&plan, |view| second_turn(view, 2));
    game.place("starting_player");
    game.choose_card("101058");
    game.settle();
    assert!(game.owned("101058") && !game.owned("101059"));
    let mut legacy: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(
        legacy["engine_revision"],
        agricola_core::CURRENT_RULES_REVISION
    );
    legacy["engine_revision"] = json!("card-batch-272-v1");
    let bytes = serde_json::to_vec(&legacy).unwrap();
    fs::write(&game.save, &bytes).unwrap();
    game.restart();
    game.cli(&["show"]);
    assert_eq!(fs::read(&game.save).unwrap(), bytes);
    let mut old_record = game.cli(&["record"]);
    old_record.as_object_mut().unwrap().remove("rules_revision");
    let old_record_path = game.save.with_file_name("unaffected-record.json");
    fs::write(&old_record_path, serde_json::to_vec(&old_record).unwrap()).unwrap();
    raw(
        &game.save,
        &["replay", "--record", old_record_path.to_str().unwrap()],
        true,
    );

    // A new successful mutation upgrades the admitted save before the owner-rule combo.
    game.drive_until(&plan, |view| second_turn(view, 3));
    game.place("starting_player");
    game.choose_card("101059");
    game.settle();
    game.restart();
    assert!(game.owned("101058") && game.owned("101059"));
    let mut affected: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(
        affected["engine_revision"],
        agricola_core::CURRENT_RULES_REVISION
    );
    affected["engine_revision"] = json!("card-batch-272-v1");
    let affected_path = game.save.with_file_name("affected-legacy.json");
    let affected_bytes = serde_json::to_vec(&affected).unwrap();
    fs::write(&affected_path, &affected_bytes).unwrap();
    let failure = raw(&affected_path, &["show"], false);
    assert!(failure["error"].as_str().unwrap().contains("RUL-037"));
    assert_eq!(fs::read(&affected_path).unwrap(), affected_bytes);
    let mut record = game.cli(&["record"]);
    assert_eq!(
        record["rules_revision"],
        agricola_core::CURRENT_RULES_REVISION
    );
    record.as_object_mut().unwrap().remove("rules_revision");
    let record_path = game.save.with_file_name("affected-record.json");
    let record_bytes = serde_json::to_vec(&record).unwrap();
    fs::write(&record_path, &record_bytes).unwrap();
    let failure = raw(
        &affected_path,
        &["replay", "--record", record_path.to_str().unwrap()],
        false,
    );
    assert!(failure["error"].as_str().unwrap().contains("RUL-037"));
    assert_eq!(fs::read(&record_path).unwrap(), record_bytes);
    assert_eq!(fs::read(&affected_path).unwrap(), affected_bytes);
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "cancel-current-trough"],
    );
    assert!(!game.owned("101059"));
    let mut undone: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    undone["engine_revision"] = json!("card-batch-272-v1");
    fs::write(&affected_path, serde_json::to_vec(&undone).unwrap()).unwrap();
    let failure = raw(&affected_path, &["show"], false);
    assert!(failure["error"].as_str().unwrap().contains("RUL-037"));
    let mut surviving = game.cli(&["record"]);
    surviving.as_object_mut().unwrap().remove("rules_revision");
    fs::write(&record_path, serde_json::to_vec(&surviving).unwrap()).unwrap();
    raw(
        &affected_path,
        &["replay", "--record", record_path.to_str().unwrap()],
        true,
    );
}

#[test]
fn fence_marker_cli_persists_retries_undo_and_public_record() {
    let seed = (0..10_000)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![agricola_core::Deck::I])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&agricola_core::cards::CardId::FencePlacer)
        })
        .unwrap();
    let plan = [["p5_wood_4", "occupation"], ["day_laborer", "fishing"]];
    let mut game = Game::new_with_decks(seed, "i");
    game.drive_until(&plan, |view| second_turn(view, 1));
    let before = game.observation.clone();
    game.place("occupation");
    game.choose_card("101263");
    game.settle();
    assert!(game.owned("101263"));
    assert!(!game.observation["fence_marker_choice"].is_null());
    game.restart();

    let prior_save = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({
        "id":"marker-unrevealed", "method":"apply", "viewer":0,
        "command":{"type":"choose_fence_marker","player":0,
            "source_card":"101263","space":"vegetable_seeds"}
    }));
    assert_eq!(rejected["ok"], false);
    assert_eq!(fs::read(&game.save).unwrap(), prior_save);

    let marker = [
        "choose-fence-marker",
        "--player",
        "0",
        "--source-card",
        "101263",
        "--space",
        "day_laborer",
        "--id",
        "fence-marker-cli",
    ];
    game.cli_apply_for(0, &marker);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &marker);
    assert_eq!(fs::read(&game.save).unwrap(), accepted);
    game.settle();
    assert_eq!(game.observation["cards"]["fence_markers"][0], "day_laborer");
    game.restart();
    let record = game.cli(&["record"]);
    assert!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["command"]["type"] == "choose_fence_marker")
    );
    let replay = game.cli(&["replay"]);
    assert_eq!(replay["observation"]["cards"], game.observation["cards"]);

    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "undo-fence-marker"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert!(game.observation["cards"]["fence_markers"][0].is_null());
    game.restart();
    let replay = game.cli(&["replay"]);
    assert_eq!(replay["observation"]["cards"], game.observation["cards"]);
}

#[test]
fn copse_cli_two_wood_slots_save_retry_reject_and_undo() {
    use agricola_core::cards::CardId;
    let seed = (0..10_000)
        .find(|&seed| {
            let view = agricola_core::Game::with_decks(seed, 0, vec![agricola_core::Deck::I])
                .unwrap()
                .observe(0)
                .unwrap();
            view.cards.hand.contains(&CardId::Copse) && view.cards.hand.contains(&CardId::Fieldsman)
        })
        .unwrap();
    let mut plan = [["p5_wood_4", "fishing"]; 14];
    plan[0][1] = "occupation";
    plan[1][0] = "starting_player";
    let mut game = Game::new_with_decks(seed, "i");
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("101219");
    game.settle();
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    game.place("starting_player");
    game.choose_card("101078");
    game.settle();
    assert!(game.owned("101078"));
    game.drive_until(&plan, |view| {
        view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
            && view["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["type"] == "place" && action["space"] == "sow_and_bake")
    });
    let before = game.observation.clone();
    let wood = inventory(&before, "wood");
    game.place("sow_and_bake");
    let prior_save = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({
        "id":"copse-invalid-slot", "method":"apply", "viewer":0,
        "command":{"type":"choose_farm","player":0,"room_costs":[],
            "plan":{"type":"sow","plantings":[
                {"site":{"kind":"card","card":"101078","slot":2},"crop":"wood"}]}}
    }));
    assert_eq!(rejected["ok"], false);
    assert_eq!(fs::read(&game.save).unwrap(), prior_save);
    let sow_plan = json!({"type":"sow","plantings":[
        {"site":{"kind":"card","card":"101078","slot":0},"crop":"wood"},
        {"site":{"kind":"card","card":"101078","slot":1},"crop":"wood"}
    ]})
    .to_string();
    let sow = [
        "farm",
        "--player",
        "0",
        "--plan",
        &sow_plan,
        "--id",
        "copse-two-slots",
    ];
    game.cli_apply_for(0, &sow);
    let accepted_save = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &sow);
    assert_eq!(fs::read(&game.save).unwrap(), accepted_save);
    game.restart();
    game.drive_until(&plan, |view| {
        view["pending"].is_null()
            && view["lifecycle"].is_null()
            && view["players"][0]["card_crops"]["stacks"]["101078"]["0"]["count"] == 4
    });
    let stacks = &game.observation["players"][0]["card_crops"]["stacks"]["101078"];
    assert_eq!(stacks["0"]["crop"], "wood");
    assert_eq!(stacks["1"]["crop"], "wood");
    assert_eq!(stacks["1"]["count"], 4);
    assert_ne!(stacks["0"]["id"], stacks["1"]["id"]);
    assert_eq!(inventory(&game.observation, "wood"), wood - 2);
    game.restart();
    let record = game.cli(&["record"]);
    assert!(record["commands"].as_array().unwrap().iter().any(|entry| {
        let plantings = &entry["command"]["plan"]["plantings"];
        plantings.as_array().is_some_and(|items| {
            items.len() == 2 && items[0]["site"]["slot"] == 0 && items[1]["site"]["slot"] == 1
        })
    }));
    let replay = game.cli(&["replay"]);
    assert_eq!(
        replay["observation"]["players"],
        game.observation["players"]
    );
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "undo-copse-two-slots"],
    );
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    game.restart();
    let replay = game.cli(&["replay"]);
    assert_eq!(
        replay["observation"]["players"],
        game.observation["players"]
    );
}

#[test]
fn lasso_cli_consecutive_family_placements_save_retry_undo_and_replay() {
    use agricola_core::cards::CardId;
    let seed = (0..1000)
        .find(|&seed| {
            let view = agricola_core::Game::with_decks(seed, 0, vec![agricola_core::Deck::I])
                .unwrap()
                .observe(0)
                .unwrap();
            view.cards.hand.contains(&CardId::Lasso)
                && view.spaces.iter().any(|space| space.id == "sheep")
        })
        .unwrap();
    let plan = [
        ["reed_bank", "day_laborer"],
        ["starting_player", "fishing"],
        ["forest", "sheep"],
    ];
    let mut game = Game::new_with_decks(seed, "i");
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    game.place("starting_player");
    game.choose_card("101088");
    game.settle();
    assert!(game.owned("101088"));
    game.drive_until(&plan, |view| {
        view["round"] == 3
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    let before = game.observation.clone();
    game.apply(json!({"type":"place","player":0,"worker":0,"space":"forest"}));
    game.drive_until(&plan, |view| {
        view["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "place"
                    && action["player"] == 0
                    && action["worker"] == 1
                    && action["space"] == "sheep"
            })
    });
    let second = json!({"type":"place","player":0,"worker":1,"space":"sheep"});
    game.apply_id("lasso-second-cli", second.clone());
    let once = fs::read(&game.save).unwrap();
    game.apply_id("lasso-second-cli", second);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    for _ in 0..120 {
        game.observe_decision();
        if game.observation["pending"].is_null() && game.observation["lifecycle"].is_null() {
            break;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        if let Some(command) = actions
            .iter()
            .find(|action| action["type"] == "advance")
            .or_else(|| {
                actions
                    .iter()
                    .find(|action| action["type"] == "finish_timing")
            })
        {
            game.apply(command.clone());
        } else if game.observation["housing"]["player"] == 0 {
            let sheep = inventory(&game.observation, "sheep");
            game.apply(json!({"type":"choose_housing","player":0,
                "plan":{"placements":[],"released":{"sheep":sheep}}}));
        } else {
            panic!("unresolved Lasso CLI action: {:?}", actions);
        }
    }
    assert!(game.observation["pending"].is_null());
    assert!(game.observation["lifecycle"].is_null());
    assert_eq!(game.observation["current_player"], 1);
    assert_eq!(game.observation["players"][0]["workers"][0], "forest");
    assert_eq!(game.observation["players"][0]["workers"][1], "sheep");
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "undo-lasso-cli"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["spaces"], before["spaces"]);
    assert_eq!(game.observation["current_player"], before["current_player"]);
    game.restart();
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn taster_cli_round_start_fee_first_family_save_retry_and_replay() {
    use agricola_core::cards::CardId;
    let seed = (0..1000)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![agricola_core::Deck::I])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::Taster)
        })
        .unwrap();
    let plan = [["occupation", "day_laborer"], ["forest", "fishing"]];
    let mut game = Game::new_with_decks(seed, "i");
    game.place("occupation");
    game.choose_card("101260");
    game.settle();
    assert!(game.owned("101260"));
    assert_eq!(game.observation["current_player"], 1);
    game.place("starting_player");
    let skip = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "finish_action")
        .unwrap()
        .clone();
    game.apply(skip);
    game.settle();
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["timing"]["choices"].as_array().is_some_and(|choices| {
                choices
                    .iter()
                    .any(|choice| choice["source_card"] == "101260")
            })
    });
    let payer_food = inventory(&game.observation, "food");
    let recipient_food = game.observation["players"][1]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0);
    let offer = game.observation["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == "101260")
        .unwrap();
    assert_eq!(offer["effect"]["kind"], "take_first_work_turn");
    assert_eq!(offer["effect"]["recipient"], 1);
    assert_eq!(offer["effect"]["fee"], 1);
    let choice = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_effect" && action["key"] == offer["key"])
        .unwrap()
        .clone();
    assert_eq!(choice["player"], 0);
    game.apply_id("taster-fee-cli", choice.clone());
    let once = fs::read(&game.save).unwrap();
    game.apply_id("taster-fee-cli", choice);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    assert_eq!(inventory(&game.observation, "food"), payer_food - 1);
    assert_eq!(
        game.observation["players"][1]["inventory"]["food"],
        recipient_food + 1
    );
    assert!(game.observation["players"][0]["workers"][0].is_null());
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
    game.place("forest");
    assert_eq!(game.observation["players"][0]["workers"][0], "forest");
    assert_eq!(game.observation["current_player"], 1);
    game.restart();
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn corn_profiteer_cli_actual_bids_save_retry_transfer_and_public_replay() {
    use agricola_core::cards::CardId;
    let seed = (0..1000)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![agricola_core::Deck::I])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::CornProfiteer)
        })
        .unwrap();
    let plan = [["occupation", "grain_seeds"]];
    let mut game = Game::new_with_decks(seed, "i");
    game.place("occupation");
    game.choose_card("101239");
    game.settle();
    assert!(game.owned("101239"));
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("grain_seeds");
    game.settle();
    assert_eq!(inventory(&game.observation, "grain"), 1);
    let before = game.observation["players"].clone();
    let owner = game.request(json!({"id":"corn-owner-view","method":"observe","player":0}));
    assert_eq!(owner["ok"], true, "{owner}");
    let view = &owner["result"];
    assert_eq!(view["cards"]["owned"][0], json!(["101239"]));
    let claims: Vec<_> = view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["type"] == "choose_effect" && action["player"] == 0)
        .collect();
    assert_eq!(
        claims.len(),
        1,
        "the only played owner ability is Corn Profiteer"
    );
    let claim = claims[0].clone();
    game.apply_id("corn-open-cli", claim.clone());
    let once = fs::read(&game.save).unwrap();
    game.apply_id("corn-open-cli", claim);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.settle();
    game.restart();
    assert!(
        game.observation["undo_barrier_warning"]
            .as_str()
            .is_some_and(|warning| !warning.is_empty())
    );
    for player in 1..=4 {
        assert_eq!(game.observation["decision_player"], player);
        let bid = game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|action| action["type"] == "offer_grain" && action["buy"] == (player <= 2))
            .unwrap()
            .clone();
        assert_eq!(bid["player"], player);
        let id = format!("corn-bid-cli-{player}");
        game.apply_id(&id, bid.clone());
        let saved = fs::read(&game.save).unwrap();
        game.apply_id(&id, bid);
        assert_eq!(fs::read(&game.save).unwrap(), saved);
        game.restart();
    }
    assert_eq!(game.observation["decision_player"], 0);
    assert_eq!(game.observation["players"], before);
    let denied = game.request(json!({"id":"corn-closed-undo-cli","method":"apply",
        "command":{"type":"undo","player":0},"viewer":0}));
    assert_eq!(denied["ok"], false, "{denied}");
    let buyer = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "select_grain_buyer" && action["buyer"] == 2)
        .unwrap()
        .clone();
    game.apply_id("corn-select-cli", buyer.clone());
    let saved = fs::read(&game.save).unwrap();
    game.apply_id("corn-select-cli", buyer);
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    game.restart();
    game.settle();
    assert_eq!(inventory(&game.observation, "grain"), 0);
    assert_eq!(
        inventory(&game.observation, "food"),
        before[0]["inventory"]["food"].as_u64().unwrap() + 2
    );
    assert_eq!(
        game.observation["players"][2]["inventory"]["food"],
        before[2]["inventory"]["food"].as_u64().unwrap() - 2
    );
    assert_eq!(game.observation["players"][2]["inventory"]["grain"], 1);
    assert_eq!(
        game.observation["players"][1]["inventory"],
        before[1]["inventory"]
    );
    assert_eq!(game.observation["current_player"], 1);
    game.restart();
    let record = game.cli(&["record"]);
    let record_json = serde_json::to_string(&record).unwrap();
    assert!(record_json.contains("offer_grain"));
    assert!(record_json.contains("select_grain_buyer"));
    assert!(!record_json.contains("attempt_event_id"));
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn chamberlain_cli_real_round_eleven_order_undo_retry_reveal_and_replay() {
    use agricola_core::{Deck, cards::CardId};
    let seed = (0..1000)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![Deck::I])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::Chamberlain)
        })
        .unwrap();
    let mut plan = [["day_laborer", "fishing"]; 11];
    plan[0] = ["occupation", "day_laborer"];
    let mut game = Game::new_with_decks(seed, "i");
    game.place("occupation");
    game.choose_card("101238");
    game.settle();
    assert!(game.owned("101238"));
    for round in 2..=10 {
        game.drive_until(&plan, |view| {
            view["round"] == round
                && view["phase"] == "work"
                && view["current_player"] == 0
                && view["pending"].is_null()
                && view["lifecycle"].is_null()
        });
    }
    game.drive_until(&plan, |view| {
        assert!(view["round"].as_u64().unwrap() <= 11);
        !view["future_round_order"].is_null()
    });
    assert_eq!(game.observation["round"], 11);
    let choice = game.observation["future_round_order"].clone();
    assert_eq!(choice["player"], 0);
    assert_eq!(choice["source_card"], "101238");
    let before_spaces = game.observation["spaces"].clone();
    let before = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({"id":"chamberlain-wrong-seat","method":"apply",
        "command":{"type":"choose_future_round_order","player":1,"order":"growth_then_plow"},"viewer":1}));
    assert_eq!(rejected["ok"], false);
    assert_eq!(fs::read(&game.save).unwrap(), before);
    game.cli_apply_for(
        0,
        &[
            "choose-future-round-order",
            "--player",
            "0",
            "--order",
            "growth_then_plow",
            "--id",
            "chamberlain-cancelled-order",
        ],
    );
    assert_eq!(game.observation["spaces"], before_spaces);
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "chamberlain-order-undo"],
    );
    assert_eq!(game.observation["future_round_order"], choice);
    assert_eq!(game.observation["spaces"], before_spaces);
    let args = [
        "choose-future-round-order",
        "--player",
        "0",
        "--order",
        "growth_then_plow",
        "--id",
        "chamberlain-final-order",
    ];
    game.cli_apply_for(0, &args);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &args);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.advance();
    assert!(
        game.observation["undo_barrier_warning"]
            .as_str()
            .is_some_and(|warning| !warning.is_empty())
    );
    game.advance();
    let after = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({"id":"chamberlain-revealed-undo","method":"apply",
        "command":{"type":"undo","player":0},"viewer":0}));
    assert_eq!(rejected["ok"], false);
    assert_eq!(fs::read(&game.save).unwrap(), after);
    for (id, round) in [
        ("family_growth_without_room", 12),
        ("plow_and_sow", 13),
        ("renovate_then_fences", 14),
    ] {
        let spaces = game.observation["spaces"].as_array().unwrap();
        assert_eq!(spaces.iter().filter(|space| space["id"] == id).count(), 1);
        let space = spaces.iter().find(|space| space["id"] == id).unwrap();
        assert_eq!(space["early_access"]["opening_round"], round);
        assert_eq!(space["early_access"]["source"]["owner"], 0);
    }
    game.drive_until(&plan, |view| {
        view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "place"
                && action["space"] == "family_growth_without_room")
    );
    game.place("family_growth_without_room");
    game.settle();
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(game.observation["current_player"], 1);
    assert!(
        !game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "place"
                && matches!(
                    action["space"].as_str(),
                    Some("plow_and_sow" | "renovate_then_fences")
                ))
    );
    game.restart();
    let record = game.cli(&["record"]);
    let orders: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "choose_future_round_order")
        .collect();
    assert_eq!(orders.len(), 1);
    assert_eq!(
        orders[0]["command"],
        json!({"type":"choose_future_round_order","player":0,"order":"growth_then_plow"})
    );
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn broom_cli_foreign_draw_and_accepted_id_retries_hide_private_cards() {
    use agricola_core::{
        Deck, LifecycleResult, LifecycleSubject, Observation, Transition, cards::CardId,
    };

    let seed = (0..1000)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![Deck::K])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::Broom)
        })
        .unwrap();
    let mut game = Game::new_with_decks(seed, "k");
    game.place("forest");
    game.drive_until(&[["forest", "starting_player"]], |view| {
        second_turn(view, 1)
    });
    game.place("starting_player");
    game.choose_card("101125");
    for step in 0..100 {
        if game.observation["lifecycle"]["operation"]["target"] == "card-random-draw" {
            if game.observation["lifecycle"]["boundary"].is_null() {
                break;
            }
            game.cli_apply_for(
                1,
                &["advance", "--id", &format!("broom-public-boundary-{step}")],
            );
        } else {
            game.advance();
        }
    }
    assert_eq!(
        game.observation["lifecycle"]["operation"]["target"],
        "card-random-draw"
    );
    assert!(game.observation["lifecycle"]["boundary"].is_null());
    assert_eq!(game.cli(&["show"])["viewer"], 1);

    let args = ["advance", "--id", "broom-foreign-draw"];
    let foreign = game.cli(&args);
    let committed = fs::read(&game.save).unwrap();
    assert_eq!(game.cli(&args), foreign);
    assert_eq!(fs::read(&game.save).unwrap(), committed);

    let owner = game.request(json!({"id":"broom-foreign-draw","method":"apply",
        "command":{"type":"advance"},"viewer":0}));
    assert_eq!(owner["ok"], true, "{owner}");
    assert_eq!(fs::read(&game.save).unwrap(), committed);
    let trusted: Transition =
        serde_json::from_value(owner["result"]["transition"].clone()).unwrap();
    let draw_index = trusted
        .lifecycle_events
        .iter()
        .position(|event| matches!(event.result, Some(LifecycleResult::MinorHandRedraw { .. })))
        .unwrap();
    let draw = &trusted.lifecycle_events[draw_index];
    let Some(LifecycleResult::MinorHandRedraw {
        player,
        discarded,
        drawn,
        ..
    }) = &draw.result
    else {
        unreachable!();
    };
    assert_eq!(*player, 0);
    assert_eq!(discarded.len(), 6);
    assert_eq!(drawn.len(), 7);
    assert_eq!(draw.operation.target, "card-random-draw");
    assert!(matches!(
        draw.subject,
        Some(LifecycleSubject::MinorHandRedraw {
            card: CardId::Broom,
            count: 7,
            ..
        })
    ));
    let mut expected = trusted.clone();
    expected.lifecycle_events[draw_index].result = None;
    let public: Transition = serde_json::from_value(foreign["transition"].clone()).unwrap();
    assert_eq!(public, expected);
    let owner_view: Observation =
        serde_json::from_value(owner["result"]["observation"].clone()).unwrap();
    assert!(owner_view.lifecycle_trace.contains(draw));
    assert!(
        drawn
            .iter()
            .all(|card| owner_view.cards.hand.contains(card))
    );
    assert!(
        discarded
            .iter()
            .all(|card| !owner_view.cards.hand.contains(card))
    );
    let foreign_view: Observation = serde_json::from_value(foreign["observation"].clone()).unwrap();
    assert!(
        foreign_view
            .lifecycle_trace
            .contains(&expected.lifecycle_events[draw_index])
    );
    let serialized = serde_json::to_string(&foreign).unwrap();
    for card in discarded.iter().chain(drawn) {
        assert!(
            !serialized.contains(&format!("\"{card}\"")),
            "private card {card} leaked"
        );
    }

    let retry = game.request(json!({"id":"broom-foreign-draw","method":"apply",
        "command":{"type":"advance"},"viewer":1}));
    assert_eq!(retry["ok"], true, "{retry}");
    assert_eq!(retry["result"], foreign);
    assert_eq!(fs::read(&game.save).unwrap(), committed);
}

#[test]
fn mixed_house_cost_cli_normal_k_hand_room_plan_save_retry_undo_replay() {
    let plan = [
        ["p5_wood_4", "occupation"],
        ["p5_wood_4", "occupation"],
        ["starting_player", "build_rooms_or_stables"],
    ];
    let mut game = Game::new_with_decks(173, "k");
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("101272");
    game.settle();
    game.drive_until(&plan, |view| second_turn(view, 2));
    game.place("occupation");
    game.choose_card("101294");
    game.settle();
    game.drive_until(&plan, |view| {
        view["round"] == 3
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    game.place("starting_player");
    game.choose_card("101136");
    game.settle();
    game.drive_until(&plan, |view| second_turn(view, 3));
    let before = game.observation.clone();
    let wood = inventory(&before, "wood");
    game.place("build_rooms_or_stables");
    let room_costs = r#"[{"kind":"modified","base_card":null,"substitutions":{"reed":{"kind":"roofs","clay":0,"wood":2},"frame":null}}]"#;
    let command = [
        "farm",
        "--player",
        "0",
        "--plan",
        r#"{"type":"build","rooms":[2],"stables":[]}"#,
        "--room-costs",
        room_costs,
        "--id",
        "mixed-house-cli-room",
    ];
    game.cli_apply_for(0, &command);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &command);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    let saved: Value = serde_json::from_slice(&once).unwrap();
    let selected = saved["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "mixed-house-cli-room")
        .unwrap();
    let mut expected_room_costs: Value = serde_json::from_str(room_costs).unwrap();
    expected_room_costs[0]["substitutions"]["construction_discount"] = Value::Null;
    expected_room_costs[0]["substitutions"]["designer"] = Value::Null;
    assert_eq!(selected["command"]["room_costs"], expected_room_costs);
    game.restart();
    game.settle();
    assert_eq!(inventory(&game.observation, "wood"), wood - 7);
    let record = game.cli(&["record"]);
    assert!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["command"]["room_costs"] == expected_room_costs)
    );
    let replay = game.cli(&["replay"]);
    assert_eq!(
        replay["observation"]["players"],
        game.observation["players"]
    );
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "mixed-house-cli-undo"],
    );
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    game.restart();
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        game.observation["players"]
    );
}

#[test]
fn k_reed_hut_cli_normal_hand_resident_placement_save_retry_undo_replay() {
    let plan = [
        ["reed_bank", "p5_reed_stone_wood"],
        ["reed_bank", "p5_reed_stone_wood"],
        ["starting_player", "forest"],
    ];
    let mut game = Game::new_with_decks(2, "k");
    game.drive_until(&plan, |view| {
        view["round"] == 3
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    game.place("starting_player");
    game.choose_card("101138");
    game.settle();
    assert!(game.observation["players"][0]["reed_hut_resident"].is_object());
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    game.drive_until(&plan, |view| {
        view["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["type"] == "place_reed_hut" && command["player"] == 0)
    });
    let before = game.observation.clone();
    let placement = [
        "place-reed-hut",
        "--player",
        "0",
        "--space",
        "plow_field",
        "--id",
        "reed-hut-cli-placement",
    ];
    game.cli_apply_for(0, &placement);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &placement);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.settle();
    let plow = [
        "farm",
        "--player",
        "0",
        "--plan",
        r#"{"type":"plow","source":{"kind":"ordinary"},"cells":[2]}"#,
        "--id",
        "reed-hut-cli-plow",
    ];
    game.cli_apply_for(0, &plow);
    game.settle();
    assert_eq!(
        game.observation["players"][0]["reed_hut_resident"]["space"],
        "plow_field"
    );
    assert_eq!(
        game.observation["players"][0]["workers"],
        before["players"][0]["workers"]
    );
    let record = game.cli(&["record"]);
    assert!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["command"]["type"] == "place_reed_hut")
    );
    let recovery: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let mut canonical =
        agricola_core::Game::with_decks(2, 0, vec![agricola_core::Deck::K]).unwrap();
    for entry in recovery["recovery_commands"].as_array().unwrap() {
        let command: agricola_core::Command =
            serde_json::from_value(entry["command"].clone()).unwrap();
        canonical
            .apply(entry["id"].as_str().unwrap(), command)
            .unwrap();
    }
    for step in 0..180 {
        let view = canonical.observe(0).unwrap();
        if view.round == 4
            && view.phase == agricola_core::Phase::Work
            && view.current_player == Some(0)
            && view.pending.is_none()
            && view.lifecycle.is_none()
        {
            break;
        }
        let command = canonical
            .recommend()
            .expect("completed round continues to the next ordinary decision");
        canonical
            .apply(&format!("hut-canonical-{step}"), command)
            .unwrap();
    }
    let canonical = canonical.observe(0).unwrap();
    assert_eq!(canonical.round, 4);
    assert_eq!(canonical.phase, agricola_core::Phase::Work);
    let replay = game.cli(&["replay"]);
    assert_eq!(
        replay["observation"]["players"],
        serde_json::to_value(canonical).unwrap()["players"]
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "reed-hut-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    game.restart();
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        game.observation["players"]
    );
}

#[test]
fn k_traveling_salesman_cli_original_replacement_save_retry_undo_replay() {
    let plan = [
        ["p5_clay_3", "occupation"],
        ["starting_player", "day_laborer"],
    ];
    let mut game = Game::new_with_decks(4, "k");
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("101281");
    game.settle();
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    let before = game.observation.clone();
    let clay = inventory(&before, "clay");
    game.place("starting_player");
    let replacement = [
        "choose-improvement-replacement",
        "--player",
        "0",
        "--opportunity-index",
        "0",
        "--id",
        "traveling-salesman-cli-replacement",
    ];
    game.cli_apply_for(0, &replacement);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &replacement);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.choose_card("101001");
    game.settle();
    assert!(game.owned("101001"));
    assert_eq!(inventory(&game.observation, "clay"), clay - 2);
    let record = game.cli(&["record"]);
    assert!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |entry| entry["command"]["type"] == "choose_improvement_replacement"
                    && entry["command"]["opportunity_index"] == 0
            )
    );
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        game.observation["players"]
    );
    game.cli_apply_for(
        0,
        &[
            "undo",
            "--player",
            "0",
            "--id",
            "traveling-salesman-cli-undo",
        ],
    );
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    game.restart();
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        game.observation["players"]
    );
}

#[test]
fn k_pieceworker_cli_original_grain_conversion_purchase_save_retry_undo_replay() {
    use agricola_core::{Deck, cards::CardId};
    let seed = (0..1000)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![Deck::K])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::Pieceworker)
        })
        .unwrap();
    let plan = [["occupation", "grain_seeds"]];
    let mut game = Game::new_with_decks(seed, "k");
    game.place("occupation");
    game.choose_card("101268");
    game.settle();
    assert!(game.owned("101268"));
    game.drive_until(&plan, |view| second_turn(view, 1));
    let checkpoint = game.observation.clone();
    let food = inventory(&checkpoint, "food");
    game.place("grain_seeds");
    assert_eq!(inventory(&game.observation, "grain"), 1);
    game.cli_apply_for(
        0,
        &[
            "convert-raw",
            "--player",
            "0",
            "--good",
            "grain",
            "--amount",
            "1",
            "--id",
            "pieceworker-original-grain-conversion",
        ],
    );
    game.settle();
    assert_eq!(inventory(&game.observation, "grain"), 0);
    assert_eq!(inventory(&game.observation, "food"), food + 1);
    let purchase = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_effect_option"
                && command["option"]
                    == json!({"kind":"pay_then_receive","cost":{"food":1},"goods":{"grain":1}})
        })
        .unwrap()
        .clone();
    let key = serde_json::to_string(&purchase["key"]).unwrap();
    let option = serde_json::to_string(&purchase["option"]).unwrap();
    let args = [
        "choose-effect-option",
        "--player",
        "0",
        "--key",
        &key,
        "--option",
        &option,
        "--id",
        "pieceworker-cli-purchase",
    ];
    game.cli_apply_for(0, &args);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &args);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    for _ in 0..120 {
        if game.observation["pending"].is_null() && game.observation["lifecycle"].is_null() {
            break;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = actions
            .iter()
            .find(|command| command["type"] == "advance")
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| command["type"] == "finish_timing")
            })
            .unwrap_or_else(|| panic!("Pieceworker purchase stalled: {actions:?}"))
            .clone();
        game.apply(command);
    }
    assert!(game.observation["pending"].is_null() && game.observation["lifecycle"].is_null());
    assert_eq!(inventory(&game.observation, "grain"), 1);
    assert_eq!(inventory(&game.observation, "food"), food);
    let record = game.cli(&["record"]);
    let purchases: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_effect_option"
                && entry["command"]["effect"]["source_card"] == "101268"
        })
        .collect();
    assert_eq!(purchases.len(), 1);
    assert_eq!(
        purchases[0]["command"]["option"],
        json!({"kind":"pay_then_receive","cost":{"food":1},"goods":{"grain":1}})
    );
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "pieceworker-cli-undo"],
    );
    assert_eq!(game.observation["players"], checkpoint["players"]);
    assert_eq!(game.observation["cards"], checkpoint["cards"]);
    game.restart();
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        game.observation["players"]
    );
}

#[test]
fn acrobat_cli_actual_movement_save_retry_undo_and_public_replay() {
    use agricola_core::{Deck, cards::CardId};
    fn after_automatic_return(mut players: Value) -> Value {
        for player in players.as_array_mut().unwrap() {
            player["workers"].as_array_mut().unwrap().fill(Value::Null);
        }
        players
    }
    let seed = (0..1000)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![Deck::K])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::Acrobat)
        })
        .unwrap();
    let plan = [["occupation", "p5_build_room_or_traveling_players"]];
    let mut game = Game::new_with_decks(seed, "k");
    game.place("occupation");
    game.choose_card("101269");
    game.settle();
    game.drive_until(&plan, |view| {
        view["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "move_family" && action["space"] == "plow_field")
    });
    let before = game.observation.clone();
    assert_eq!(
        before["players"][0]["workers"][1],
        "p5_build_room_or_traveling_players"
    );
    let movement = [
        "move-family",
        "--player",
        "0",
        "--worker",
        "1",
        "--source",
        "101269",
        "--space",
        "plow_field",
        "--id",
        "acrobat-cli-move",
    ];
    game.cli_apply_for(0, &movement);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &movement);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    let saved: Value = serde_json::from_slice(&once).unwrap();
    assert!(
        saved["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["command"]
                    == json!({"type":"move_family","player":0,"worker":1,
            "source":"101269","space":"plow_field"})
            })
    );
    game.restart();
    game.settle();
    game.cli_apply_for(
        0,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            r#"{"type":"plow","source":{"kind":"ordinary"},"cells":[2]}"#,
            "--id",
            "acrobat-cli-plow",
        ],
    );
    game.settle();
    assert_eq!(game.observation["players"][0]["workers"][1], "plow_field");
    assert_eq!(
        game.observation["players"][0]["farm"]["cells"][2]["kind"],
        "field"
    );
    let record = game.cli(&["record"]);
    assert!(record["commands"].as_array().unwrap().iter().any(|entry| {
        entry["command"]["type"] == "move_family" && entry["command"]["source"] == "101269"
    }));
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        after_automatic_return(game.observation["players"].clone())
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "acrobat-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    let decline = [
        "finish-work-movements",
        "--player",
        "0",
        "--id",
        "acrobat-cli-decline",
    ];
    game.cli_apply_for(0, &decline);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &decline);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    let record = game.cli(&["record"]);
    let decisions = record["commands"].as_array().unwrap();
    assert!(
        decisions
            .iter()
            .any(|entry| entry["command"]["type"] == "finish_work_movements")
    );
    assert!(
        !decisions
            .iter()
            .any(|entry| entry["command"]["type"] == "move_family")
    );
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        after_automatic_return(before["players"].clone())
    );
}

#[test]
fn k_wood_carver_cli_normal_k_hand_stable_save_retry_undo_replay() {
    let plan = [
        ["p5_wood_4", "occupation"],
        ["build_rooms_or_stables", "forest"],
    ];
    let mut game = Game::new_with_decks(1, "k");
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("101301");
    game.settle();
    assert!(game.owned("101301"));
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    let before = game.observation.clone();
    let wood = inventory(&before, "wood");
    assert_eq!(wood, 4);
    game.place("build_rooms_or_stables");
    let before_choice = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({
        "id":"carver-invalid-scope", "method":"apply", "viewer":0,
        "command":{"type":"choose_farm","player":0,
            "plan":{"type":"build","rooms":[],"stables":[2]},
            "wood_carver":{"kind":"stables","amount":9}}
    }));
    assert_eq!(rejected["ok"], false, "{rejected}");
    assert_eq!(fs::read(&game.save).unwrap(), before_choice);
    let command = [
        "farm",
        "--player",
        "0",
        "--plan",
        r#"{"type":"build","rooms":[],"stables":[2]}"#,
        "--wood-carver",
        r#"{"kind":"stables"}"#,
        "--id",
        "carver-cli-stable",
    ];
    game.cli_apply_for(0, &command);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &command);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    let saved: Value = serde_json::from_slice(&once).unwrap();
    assert!(
        saved["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["id"] == "carver-cli-stable"
                    && entry["command"]["wood_carver"] == json!({"kind":"stables"})
            })
    );
    game.restart();
    game.settle();
    assert_eq!(inventory(&game.observation, "wood"), wood - 1);
    let record = game.cli(&["record"]);
    assert!(record["commands"].as_array().unwrap().iter().any(|entry| {
        entry["command"]["type"] == "choose_farm"
            && entry["command"]["wood_carver"] == json!({"kind":"stables"})
    }));
    let replay = game.cli(&["replay"]);
    assert_eq!(
        replay["observation"]["players"],
        game.observation["players"]
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "carver-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    game.restart();
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        before["players"]
    );
}

#[test]
fn k_fence_overseer_cli_new_stable_save_retry_undo_public_replay() {
    use agricola_core::{Deck, cards::CardId};
    let seed = (0..1000)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![Deck::K])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::FenceOverseer)
        })
        .unwrap();
    let plan = [
        ["p5_wood_4", "occupation"],
        ["build_rooms_or_stables", "forest"],
    ];
    let mut game = Game::new_with_decks(seed, "k");
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("101312");
    game.settle();
    assert!(game.owned("101312"));
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    let before = game.observation.clone();
    let wood = inventory(&before, "wood");
    let food = inventory(&before, "food");
    assert_eq!(wood, 4);
    assert!(food >= 1);
    game.place("build_rooms_or_stables");
    game.cli_apply_for(
        0,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            r#"{"type":"build","rooms":[],"stables":[14]}"#,
            "--id",
            "overseer-cli-build-stable",
        ],
    );
    game.settle();
    let offer = game.observation["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == "101312")
        .unwrap();
    let choice = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_effect" && action["key"] == offer["key"])
        .unwrap()
        .clone();
    game.apply_id("overseer-cli-accept", choice.clone());
    let accepted = fs::read(&game.save).unwrap();
    game.apply_id("overseer-cli-accept", choice);
    assert_eq!(fs::read(&game.save).unwrap(), accepted);
    game.restart();
    game.settle();
    let fence = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_farm" && action["plan"]["type"] == "fence")
        .unwrap()
        .clone();
    assert_eq!(fence["plan"]["edges"].as_array().unwrap().len(), 4);
    let encoded = serde_json::to_string(&fence["plan"]).unwrap();
    let command = [
        "farm",
        "--player",
        "0",
        "--plan",
        &encoded,
        "--id",
        "overseer-cli-enclose-new-stable",
    ];
    game.cli_apply_for(0, &command);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &command);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.settle();
    assert_eq!(inventory(&game.observation, "wood"), wood - 2);
    assert_eq!(inventory(&game.observation, "food"), food - 1);
    assert_eq!(
        game.observation["players"][0]["farm"]["stables"],
        json!([14])
    );
    assert_eq!(
        game.observation["players"][0]["farm"]["fences"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let record = game.cli(&["record"]);
    assert!(record["commands"].as_array().unwrap().iter().any(|entry| {
        entry["command"]["type"] == "choose_farm" && entry["command"]["plan"] == fence["plan"]
    }));
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        game.observation["players"]
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "overseer-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    game.restart();
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        before["players"]
    );
}

#[test]
fn k_resource_seller_cli_actual_receipt_save_retry_undo_public_replay() {
    use agricola_core::{Deck, cards::CardId};
    let seller = CardId::try_from(101310).unwrap();
    let seed = (0..1000)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![Deck::K])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&seller)
        })
        .unwrap();
    let plan = [["occupation", "forest"]];
    let mut game = Game::new_with_decks(seed, "k");
    game.place("occupation");
    game.choose_card("101310");
    game.settle();
    assert!(game.owned("101310"));
    game.drive_until(&plan, |view| second_turn(view, 1));
    let before = game.observation.clone();
    let wood = inventory(&before, "wood");
    game.place("forest");
    let offer = game.observation["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == "101310")
        .unwrap();
    assert_eq!(offer["effect"]["kind"], "receive_resource_stock");
    let selected = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_effect_option"
                && command["key"] == offer["key"]
                && command["option"] == json!({"kind":"receive","goods":{"wood":1}})
        })
        .unwrap()
        .clone();
    assert_eq!(inventory(&game.observation, "wood"), wood + 3);
    game.restart();
    let key = serde_json::to_string(&selected["key"]).unwrap();
    let option = serde_json::to_string(&selected["option"]).unwrap();
    let command = [
        "choose-effect-option",
        "--player",
        "0",
        "--key",
        &key,
        "--option",
        &option,
        "--id",
        "seller-cli-stock",
    ];
    game.cli_apply_for(0, &command);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &command);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    for _ in 0..120 {
        if game.observation["pending"].is_null() && game.observation["lifecycle"].is_null() {
            break;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = actions
            .iter()
            .find(|command| command["type"] == "advance")
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| command["type"] == "finish_timing")
            })
            .unwrap_or_else(|| panic!("Resource Seller receipt stalled: {actions:?}"))
            .clone();
        game.apply(command);
    }
    assert!(game.observation["pending"].is_null() && game.observation["lifecycle"].is_null());
    assert_eq!(inventory(&game.observation, "wood"), wood + 4);
    let stock = game.observation["cards"]["stocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|stock| stock["card"] == "101310")
        .unwrap();
    assert_eq!(stock["selection"], "top_first");
    assert!(stock.get("top_first").is_none());
    assert_eq!(
        stock["goods"],
        json!(["clay", "reed", "clay", "stone", "clay", "stone"])
    );
    let receipts: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "ability_receipt"
                && event["result"]["source"]["source"]["source"]["card"] == "101310"
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["result"]["from"]["kind"], "card_stock");
    assert_eq!(receipts[0]["result"]["from"]["card"], "101310");
    let record = game.cli(&["record"]);
    let choices: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_effect_option"
                && entry["command"]["effect"]["source_card"] == "101310"
        })
        .collect();
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0]["command"]["option"], selected["option"]);
    let replay = game.cli(&["replay"])["observation"].clone();
    assert_eq!(
        canonical_replay_observation(replay),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "seller-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    game.restart();
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        before["players"]
    );
}

#[test]
fn z_keg_guest_plays_gentleman_on_actual_final_action_save_retry_undo_and_public_replay() {
    use agricola_core::{Deck, cards::CardId};
    let decks = vec![Deck::E, Deck::I, Deck::K, Deck::Z];
    let seed = (0..8192)
        .find(|&seed| {
            let game = agricola_core::Game::with_decks(seed, 0, decks.clone()).unwrap();
            let observation = game.observe(0).unwrap();
            observation.cards.hand.contains(&CardId::Keg)
                && observation.cards.hand.contains(&CardId::Gentleman)
        })
        .expect("normal E/I/K/Z hand contains Keg and Gentleman");
    let plan = [["forest", "starting_player"]];
    let mut game = Game::new_with_decks(seed, "e,i,k,z");
    let hand_count = game.observation["cards"]["hand_counts"][1]
        .as_u64()
        .unwrap();
    game.place("forest");
    game.settle();
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("starting_player");
    game.choose_card("103314");
    game.settle();
    assert!(!game.owned("103314"));
    assert_eq!(game.observation["cards"]["hand_counts"][1], hand_count + 1);
    assert_eq!(
        game.observation["players"][0]["guest_workers"],
        json!([{"timing":"after_ordinary_people","use_decision":"undecided","round":1,"space":null}])
    );
    game.drive_until(&plan, |view| {
        view["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_delayed_guest" && action["player"] == 0)
    });
    let before_offer = game.observation.clone();
    let before_offer_record = game.cli(&["record"]);
    let decline = [
        "choose-delayed-guest",
        "--player",
        "0",
        "--guest",
        "0",
        "--use-guest",
        "false",
        "--id",
        "keg-cli-decline",
    ];
    game.cli_apply_for(0, &decline);
    let declined = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &decline);
    assert_eq!(fs::read(&game.save).unwrap(), declined);
    game.restart();
    game.drive_until(&plan, |view| {
        view["phase"] == "work_phase_complete"
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    assert_eq!(
        game.observation["players"][0]["guest_workers"][0]["use_decision"],
        "declined"
    );
    assert!(game.observation["players"][0]["guest_workers"][0]["space"].is_null());
    assert!(
        game.cli(&["record"])["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["command"]
                    == json!({"type":"choose_delayed_guest","player":0,"guest":0,"use_guest":false})
            })
    );
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "keg-cli-undo-decline"],
    );
    assert_eq!(game.observation["players"], before_offer["players"]);
    assert_eq!(game.observation["cards"], before_offer["cards"]);
    assert_eq!(game.cli(&["record"]), before_offer_record);
    game.restart();
    let accept = [
        "choose-delayed-guest",
        "--player",
        "0",
        "--guest",
        "0",
        "--use-guest",
        "true",
        "--id",
        "keg-cli-accept",
    ];
    game.cli_apply_for(0, &accept);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &accept);
    assert_eq!(fs::read(&game.save).unwrap(), accepted);
    game.restart();
    assert_eq!(
        game.observation["players"][0]["guest_workers"][0]["use_decision"],
        "accepted"
    );
    game.drive_until(&plan, |view| {
        view["round"] == 1
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
            && view["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["type"] == "place_guest" && action["space"] == "occupation")
    });
    assert!(
        game.observation["players"]
            .as_array()
            .unwrap()
            .iter()
            .all(|player| player["workers"]
                .as_array()
                .unwrap()
                .iter()
                .all(|worker| !worker.is_null()))
    );
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let food = inventory(&before, "food");
    let place = [
        "place-guest",
        "--player",
        "0",
        "--guest",
        "0",
        "--space",
        "occupation",
        "--id",
        "keg-cli-final-guest",
    ];
    game.cli_apply_for(0, &place);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &place);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.settle();
    let choose = [
        "choose-card",
        "--player",
        "0",
        "--card",
        "103326",
        "--id",
        "keg-cli-gentleman",
    ];
    game.cli_apply_for(0, &choose);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &choose);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.drive_until(&plan, |view| {
        view["phase"] == "work_phase_complete"
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    assert!(game.owned("103326"));
    assert_eq!(inventory(&game.observation, "food"), food + 2);
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        game.observation["players"][0]["guest_workers"][0]["space"],
        "occupation"
    );
    let receipts: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "ability_receipt"
                && event["result"]["source"]["source"]["source"]["card"] == "103326"
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["result"]["goods"], json!({"food":2}));
    let record = game.cli(&["record"]);
    assert!(record["commands"].as_array().unwrap().iter().any(|entry| {
        entry["command"]["type"] == "place_guest" && entry["command"]["space"] == "occupation"
    }));
    let guest_choices: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "choose_delayed_guest")
        .map(|entry| entry["command"].clone())
        .collect();
    assert_eq!(
        guest_choices,
        vec![json!({"type":"choose_delayed_guest","player":0,"guest":0,"use_guest":true})]
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "keg-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.cli(&["record"]), before_record);
    game.restart();
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        before["players"]
    );
    game.apply(json!({"type":"place_guest","player":0,"guest":0,"space":"occupation"}));
    game.settle();
    game.choose_card("103326");
    // Public replay advances automatic phase changes to the next real decision.
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["phase"] == "work"
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert_eq!(
        replay.as_object().unwrap().len(),
        live.as_object().unwrap().len()
    );
    for (key, expected) in live.as_object().unwrap() {
        assert!(
            replay.get(key) == Some(expected),
            "public replay differs in observation field {key}"
        );
    }
}

#[test]
fn z_village_beauty_normal_deal_builds_room_then_grows_without_placement_and_replays() {
    use agricola_core::{Deck, cards::CardId};
    let decks = vec![Deck::E, Deck::Z];
    let seed = (0..300)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, decks.clone())
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::VillageBeauty)
        })
        .expect("normal E+Z deal contains Village Beauty");
    let plan = [
        ["day_laborer", "p5_reed_stone_wood"],
        ["p5_wood_4", "reed_bank"],
        ["build_rooms_or_stables", "occupation"],
        ["day_laborer", "reed_bank"],
    ];
    let mut game = Game::new_with_decks(seed, "e,z");
    game.drive_until(&plan, |view| {
        view["round"] == 3
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    game.place("build_rooms_or_stables");
    let room = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_farm"
                && action["plan"]["type"] == "build"
                && action["plan"]["rooms"]
                    .as_array()
                    .is_some_and(|rooms| rooms.len() == 1)
                && action["plan"]["stables"]
                    .as_array()
                    .is_some_and(Vec::is_empty)
        })
        .expect("normal wood and reed collection pays for one room")
        .clone();
    game.apply(room);
    game.settle();
    game.drive_until(&plan, |view| second_turn(view, 3));
    game.place("occupation");
    game.choose_card("103325");
    game.settle();
    assert!(game.owned("103325"));
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let food = inventory(&before, "food");
    let owner = game.request(json!({"id":"beauty-owner-view","method":"observe","player":0}));
    assert_eq!(owner["ok"], true, "{owner}");
    let growth = owner["result"]["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_effect" && action["player"] == 0)
        .expect("Village Beauty offers a paid workerless birth")
        .clone();
    let key = serde_json::to_string(&growth["key"]).unwrap();
    let choose = [
        "choose-effect",
        "--player",
        "0",
        "--key",
        &key,
        "--id",
        "beauty-cli-growth",
    ];
    game.cli_apply_for(0, &choose);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &choose);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.settle();
    assert_eq!(inventory(&game.observation, "food"), food - 3);
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert!(game.observation["players"][0]["workers"][2].is_null());
    assert_eq!(game.observation["players"][0]["newborns"], json!([2]));
    assert_eq!(
        game.observation["worker_availability"][0][2]["kind"],
        "newborn"
    );
    assert_eq!(game.observation["current_player"], before["current_player"]);
    assert_eq!(game.observation["spaces"], before["spaces"]);
    let births: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "family_grow_body")
        .collect();
    assert_eq!(births.len(), 1);
    assert_eq!(
        births[0]["family"]["origin"],
        json!({"kind":"card_effect","source":"103325"})
    );
    assert_eq!(births[0]["family"]["newborn_workers"], json!([2]));
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "beauty-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.observation["trace"], before["trace"]);
    assert_eq!(game.cli(&["record"]), before_record);
    game.apply(growth);
    game.settle();
    game.drive_until(&plan, |view| {
        view["round"] == 4
            && view["phase"] == "work"
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    assert_eq!(
        game.observation["worker_availability"][0][2]["kind"],
        "available"
    );
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn z_maypole_normal_deal_places_a_fallen_pole_with_save_retry_undo_and_public_replay() {
    use agricola_core::{Deck, cards::CardId};
    let decks = vec![Deck::E, Deck::Z];
    let seed = (0..300)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, decks.clone())
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::Maypole)
        })
        .expect("normal E+Z deal contains Maypole");
    let plan = [
        ["p5_wood_4", "starting_player"],
        ["day_laborer", "reed_bank"],
    ];
    let mut game = Game::new_with_decks(seed, "e,z");
    game.drive_until(&plan, |view| second_turn(view, 1));
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let play_maypole = |game: &mut Game| {
        game.place("starting_player");
        game.choose_card("103320");
        game.settle();
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|action| {
                action["type"] == "choose_effect_option"
                    && action["option"]["movement"]["kind"] == "place_maypole"
                    && action["option"]["movement"]["cell"] == 2
            })
            .expect("Maypole offers an actual unused cell")
            .clone()
    };
    let place = play_maypole(&mut game);
    let v2_bytes = |mut value: Value, revision_field: &str| {
        assert_eq!(value[revision_field], agricola_core::CURRENT_RULES_REVISION);
        value[revision_field] = json!("card-batch-272-v2");
        serde_json::to_vec(&value).unwrap()
    };
    let pending = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    fs::write(&game.save, v2_bytes(pending, "engine_revision")).unwrap();
    game.restart();
    let key = serde_json::to_string(&place["key"]).unwrap();
    let option = serde_json::to_string(&place["option"]).unwrap();
    let choose = [
        "choose-effect-option",
        "--player",
        "0",
        "--key",
        &key,
        "--option",
        &option,
        "--id",
        "maypole-cli-place",
    ];
    game.cli_apply_for(0, &choose);
    let once = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, &choose);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.drive_until(&plan, |view| {
        view["players"][0]["farm"]["cells"][2]["kind"] == "maypole"
    });
    let farm = &game.observation["players"][0]["farm"];
    assert_eq!(farm["cells"][2], json!({"kind":"maypole","standing":false}));
    assert_eq!(farm["fences"], json!([]));
    let farm: agricola_core::farm::Farm = serde_json::from_value(farm.clone()).unwrap();
    assert_eq!(farm.used_fence_pieces(), 1);
    assert!(game.owned("103320"));
    assert_eq!(
        inventory(&game.observation, "wood"),
        inventory(&before, "wood") - 1
    );
    game.settle();
    let record = game.cli(&["record"]);
    let movements: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["effect"]["source_card"] == "103320")
        .filter_map(|entry| entry["command"]["option"]["movement"]["kind"].as_str())
        .collect();
    assert_eq!(movements, ["place_maypole"]);
    let historical_path = game.save.with_file_name("v2-maypole.json");
    let historical = historical_path.to_str().unwrap();
    let saved = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    for (bytes, args) in [
        (
            v2_bytes(saved, "engine_revision"),
            ["--save", historical, "show"],
        ),
        (
            v2_bytes(record, "rules_revision"),
            ["replay", "--record", historical],
        ),
    ] {
        fs::write(&historical_path, &bytes).unwrap();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_agricola"))
            .args(args)
            .output()
            .unwrap();
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(!output.status.success(), "{response}");
        assert_eq!(response["ok"], false);
        assert!(
            response["error"]
                .as_str()
                .unwrap()
                .contains("contains a Maypole decision under the previous rules"),
            "{response}"
        );
        assert_eq!(fs::read(&historical_path).unwrap(), bytes);
    }
    assert!(
        game.observation["trace"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| { event["operation"]["target"] != "fence-build" })
    );
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "maypole-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.observation["trace"], before["trace"]);
    assert_eq!(game.cli(&["record"]), before_record);
    let place = play_maypole(&mut game);
    game.apply(place);
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["option"]["movement"]["kind"] != "tip_maypole")
    );
    game.restart();
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn z_giant_pumpkin_normal_deal_cooks_stored_vegetable_with_owned_fireplace_and_replays() {
    use agricola_core::cards::CardId;

    fn settle_operation(game: &mut Game) {
        for _ in 0..120 {
            if game.observation["pending"].is_null() && game.observation["lifecycle"].is_null() {
                return;
            }
            let actions = game.observation["legal_actions"].as_array().unwrap();
            let continuation = actions
                .iter()
                .find(|action| action["type"] == "advance")
                .or_else(|| {
                    actions
                        .iter()
                        .find(|action| action["type"] == "finish_timing")
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|action| action["type"] == "finish_action")
                })
                .unwrap_or_else(|| panic!("Giant Pumpkin operation stalled: {actions:?}"))
                .clone();
            game.apply(continuation);
        }
        panic!("Giant Pumpkin operation did not settle");
    }

    let plan = [
        ["occupation", "starting_player"],
        ["p5_clay_3", "major_or_minor"],
    ];
    let mut game = Game::new_with_decks(282, "e,z");
    let gardener = serde_json::to_value(CardId::HobbyFarmer).unwrap();
    let fireplace = serde_json::to_value(CardId::Fireplace2).unwrap();
    for card in [json!("103323"), gardener.clone()] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&card)
        );
    }
    game.place("occupation");
    game.choose_card(gardener.as_str().unwrap());
    settle_operation(&mut game);
    assert_eq!(inventory(&game.observation, "vegetable"), 1);
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("starting_player");
    game.choose_card("103323");
    settle_operation(&mut game);
    assert!(game.owned("103323"));
    assert_eq!(inventory(&game.observation, "vegetable"), 0);
    let stored = &game.observation["cards"]["stored_crops"][0];
    assert_eq!(stored["owner"], 0);
    assert_eq!(stored["card"], "103323");
    assert_eq!(stored["crops"], json!({"vegetable":1}));
    let pumpkin_activation = stored["activation_event_id"].clone();
    let payment = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == "103323")
        .expect("the normal card play actually paid its vegetable");
    assert_eq!(payment["card"]["payment"], json!({"vegetable":1}));
    assert_eq!(payment["card"]["result"]["card"], "103323");
    let raw_before = game.observation.clone();
    let raw_record = game.cli(&["record"]);
    let raw_food = inventory(&raw_before, "food");
    let owner =
        game.request(json!({"id":"giant-pumpkin-raw-menu", "method":"observe", "player":0}));
    assert_eq!(owner["ok"], true, "{owner}");
    let raw = owner["result"]["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_effect_option"
                && action["option"] == json!({"kind":"convert_stored_crop","method":{"kind":"raw"}})
        })
        .expect("the stored vegetable may become one food without equipment")
        .clone();
    let raw_key = serde_json::to_string(&raw["key"]).unwrap();
    let raw_option = serde_json::to_string(&raw["option"]).unwrap();
    let raw_choose = [
        "choose-effect-option",
        "--player",
        "0",
        "--key",
        &raw_key,
        "--option",
        &raw_option,
        "--id",
        "giant-pumpkin-cli-raw",
    ];
    game.cli_apply_for(0, &raw_choose);
    let raw_once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &raw_choose);
    assert_eq!(fs::read(&game.save).unwrap(), raw_once);
    game.restart();
    settle_operation(&mut game);
    assert_eq!(inventory(&game.observation, "food"), raw_food + 1);
    assert_eq!(inventory(&game.observation, "vegetable"), 0);
    assert_eq!(game.observation["cards"]["stored_crops"], json!([]));
    let raw_receipt = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "stored_crop_conversion"
        })
        .unwrap();
    assert_eq!(
        raw_receipt["result"]["quote"]["method"],
        json!({"kind":"raw"})
    );
    assert_eq!(
        raw_receipt["result"]["quote"]["input"],
        json!({"vegetable":1})
    );
    assert_eq!(raw_receipt["result"]["quote"]["output"], json!({"food":1}));
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(
        0,
        &[
            "undo",
            "--player",
            "0",
            "--id",
            "giant-pumpkin-cli-raw-undo",
        ],
    );
    assert_eq!(game.observation["players"], raw_before["players"]);
    assert_eq!(game.observation["cards"], raw_before["cards"]);
    assert_eq!(game.observation["trace"], raw_before["trace"]);
    assert_eq!(game.cli(&["record"]), raw_record);
    game.restart();
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    game.place("p5_clay_3");
    settle_operation(&mut game);
    game.drive_until(&plan, |view| second_turn(view, 2));
    let clay = inventory(&game.observation, "clay");
    game.place("major_or_minor");
    game.choose_card(fireplace.as_str().unwrap());
    for _ in 0..120 {
        if game.observation["pending"].is_null() && game.observation["lifecycle"].is_null() {
            break;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let continuation = actions
            .iter()
            .find(|action| action["type"] == "advance")
            .or_else(|| {
                actions
                    .iter()
                    .find(|action| action["type"] == "finish_timing")
            })
            .or_else(|| {
                actions
                    .iter()
                    .find(|action| action["type"] == "finish_action")
            })
            .unwrap_or_else(|| panic!("fireplace play stalled: {actions:?}"))
            .clone();
        game.apply(continuation);
    }
    assert!(game.observation["pending"].is_null() && game.observation["lifecycle"].is_null());
    assert!(game.owned(fireplace.as_str().unwrap()));
    assert_eq!(inventory(&game.observation, "clay"), clay - 2);
    assert_eq!(
        game.observation["cards"]["stored_crops"][0]["crops"],
        json!({"vegetable":1})
    );
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let food = inventory(&before, "food");
    let owner =
        game.request(json!({"id":"giant-pumpkin-owner-menu", "method":"observe", "player":0}));
    assert_eq!(owner["ok"], true, "{owner}");
    let conversion = owner["result"]["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_effect_option"
                && action["option"]["kind"] == "convert_stored_crop"
                && action["option"]["method"]["kind"] == "equipment"
                && action["option"]["method"]["equipment_source"]["kind"] == "owned"
                && action["option"]["method"]["equipment_source"]["source"]["kind"] == "physical"
                && action["option"]["method"]["equipment_source"]["source"]["source"]["card"]
                    == fireplace
        })
        .expect("the stored vegetable uses the actually owned fireplace recipe")
        .clone();
    assert_eq!(conversion["key"]["instance_id"], pumpkin_activation);
    let key = serde_json::to_string(&conversion["key"]).unwrap();
    let option = serde_json::to_string(&conversion["option"]).unwrap();
    let choose = [
        "choose-effect-option",
        "--player",
        "0",
        "--key",
        &key,
        "--option",
        &option,
        "--id",
        "giant-pumpkin-cli-cook",
    ];
    game.cli_apply_for(0, &choose);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &choose);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    for _ in 0..120 {
        if game.observation["pending"].is_null() && game.observation["lifecycle"].is_null() {
            break;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let continuation = actions
            .iter()
            .find(|action| action["type"] == "advance")
            .or_else(|| {
                actions
                    .iter()
                    .find(|action| action["type"] == "finish_timing")
            })
            .unwrap_or_else(|| panic!("stored pumpkin conversion stalled: {actions:?}"))
            .clone();
        game.apply(continuation);
    }
    assert!(game.observation["pending"].is_null() && game.observation["lifecycle"].is_null());
    assert_eq!(inventory(&game.observation, "food"), food + 2);
    assert_eq!(inventory(&game.observation, "vegetable"), 0);
    assert_eq!(game.observation["cards"]["stored_crops"], json!([]));
    assert_eq!(
        game.observation["players"][0]["workers"],
        before["players"][0]["workers"]
    );
    assert_eq!(game.observation["spaces"], before["spaces"]);
    let receipt = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "stored_crop_conversion"
        })
        .expect("the successful conversion records its real equipment quote");
    assert_eq!(
        receipt["result"]["source"]["source"]["source"]["card"],
        "103323"
    );
    assert_eq!(
        receipt["result"]["source"]["source"]["source"]["activation_event_id"],
        pumpkin_activation
    );
    assert_eq!(
        receipt["result"]["quote"]["method"]["equipment_source"]["source"]["source"]["card"],
        fireplace
    );
    assert_eq!(
        receipt["result"]["quote"]["method"]["equipment_source"]["kind"],
        "owned"
    );
    assert_eq!(
        receipt["result"]["quote"]["method"]["equipment_source"]["source"]["kind"],
        "physical"
    );
    assert_eq!(receipt["result"]["quote"]["input"], json!({"vegetable":1}));
    assert_eq!(receipt["result"]["quote"]["output"], json!({"food":2}));
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "giant-pumpkin-cli-undo"],
    );
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.observation["trace"], before["trace"]);
    assert_eq!(game.cli(&["record"]), before_record);
    game.restart();
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn z_pumpkin_oil_normal_deal_stores_personal_vegetable_and_replays() {
    let plan = [
        ["plow_field", "occupation"],
        ["starting_player", "occupation"],
        ["day_laborer", "reed_bank"],
    ];
    let mut game = Game::new_with_decks(1653, "e,z");
    for card in ["103319", "101180", "101147"] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    game.place("plow_field");
    let plow = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_farm" && action["plan"]["type"] == "plow")
        .expect("ordinary action offers a real field")
        .clone();
    game.apply(plow);
    game.settle();
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("101180");
    game.settle();
    let sow = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_farm"
                && action["plan"]["type"] == "sow"
                && action["plan"]["plantings"]
                    .as_array()
                    .is_some_and(|plantings| {
                        plantings.len() == 1 && plantings[0]["crop"] == "vegetable"
                    })
        })
        .expect("Hobby Farmer sows its actually received vegetable")
        .clone();
    game.apply(sow);
    game.settle();
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    assert_eq!(inventory(&game.observation, "vegetable"), 0);
    game.place("starting_player");
    game.choose_card("103319");
    game.settle();
    assert!(game.owned("103319"));
    game.drive_until(&plan, |view| second_turn(view, 2));
    game.place("occupation");
    game.choose_card("101147");
    game.settle();
    game.drive_until(&plan, |view| {
        view["round"] == 3
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let vegetable = inventory(&before, "vegetable");
    let food = inventory(&before, "food");
    assert!(vegetable > 0, "Land Agent received personal stock");
    assert_eq!(before["cards"]["stored_crops"], json!([]));
    let storage = before["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_effect" && action["player"] == 0)
        .expect("Pumpkin Oil offers actual personal-vegetable storage")
        .clone();
    let key = serde_json::to_string(&storage["key"]).unwrap();
    let choose = [
        "choose-effect",
        "--player",
        "0",
        "--key",
        &key,
        "--id",
        "pumpkin-oil-cli-store",
    ];
    game.cli_apply_for(0, &choose);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &choose);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.settle();
    assert_eq!(inventory(&game.observation, "vegetable"), vegetable - 1);
    assert_eq!(inventory(&game.observation, "food"), food + 3);
    assert_eq!(
        game.observation["cards"]["stored_crops"][0]["card"],
        "103319"
    );
    assert_eq!(game.observation["cards"]["stored_crops"][0]["owner"], 0);
    assert_eq!(
        game.observation["cards"]["stored_crops"][0]["crops"],
        json!({"vegetable":1})
    );
    assert_eq!(
        game.observation["players"][0]["farm"],
        before["players"][0]["farm"]
    );
    assert_eq!(
        game.observation["players"][0]["workers"],
        before["players"][0]["workers"]
    );
    assert_eq!(game.observation["spaces"], before["spaces"]);
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| { action["type"] != "choose_effect" || action["key"] != storage["key"] }),
        "one storage payment per round"
    );
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "pumpkin-oil-cli-undo"],
    );
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.observation["trace"], before["trace"]);
    assert_eq!(game.cli(&["record"]), before_record);
    game.restart();
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn z_seed_trader_normal_deal_buys_vegetable_first_and_preserves_stock_through_replay() {
    use agricola_core::{Deck, cards::CardId};
    let seed = (0..300)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![Deck::E, Deck::Z])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::SeedTrader)
        })
        .expect("normal E/Z hand contains Seed Trader");
    let plan = [["day_laborer", "occupation"]];
    let mut game = Game::new_with_decks(seed, "e,z");
    game.place("day_laborer");
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("103332");
    game.settle();
    assert!(game.owned("103332"));
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let food = inventory(&before, "food");
    assert!(food >= 3);
    let stock = before["cards"]["stocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|stock| stock["card"] == "103332")
        .unwrap();
    assert_eq!(stock["owner"], 0);
    assert_eq!(stock["selection"], "any");
    assert!(stock.get("top_first").is_none());
    assert_eq!(
        stock["goods"],
        json!(["grain", "grain", "vegetable", "vegetable"])
    );
    let owner = game.request(json!({
        "id":"seed-trader-owner-menu", "method":"observe", "player":0
    }));
    assert_eq!(owner["ok"], true, "{owner}");
    let purchase = owner["result"]["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_effect" && action["key"]["ability_index"] == 1)
        .expect("either crop can be bought before taking grain")
        .clone();
    let key = serde_json::to_string(&purchase["key"]).unwrap();
    let command = [
        "choose-effect",
        "--player",
        "0",
        "--key",
        &key,
        "--id",
        "seed-trader-cli-vegetable",
    ];
    game.cli_apply_for(0, &command);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &command);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    for _ in 0..120 {
        if game.observation["pending"].is_null() && game.observation["lifecycle"].is_null() {
            break;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let continuation = actions
            .iter()
            .find(|action| action["type"] == "advance")
            .or_else(|| {
                actions
                    .iter()
                    .find(|action| action["type"] == "finish_timing")
            })
            .unwrap_or_else(|| panic!("Seed Trader purchase stalled: {actions:?}"))
            .clone();
        game.apply(continuation);
    }
    assert!(game.observation["pending"].is_null() && game.observation["lifecycle"].is_null());
    assert_eq!(inventory(&game.observation, "food"), food - 3);
    assert_eq!(inventory(&game.observation, "vegetable"), 1);
    assert_eq!(inventory(&game.observation, "grain"), 0);
    assert_eq!(game.observation["current_player"], before["current_player"]);
    assert_eq!(
        game.observation["players"][0]["workers"],
        before["players"][0]["workers"]
    );
    assert_eq!(game.observation["spaces"], before["spaces"]);
    let stock = game.observation["cards"]["stocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|stock| stock["card"] == "103332")
        .unwrap();
    assert_eq!(stock["selection"], "any");
    assert_eq!(stock["goods"], json!(["grain", "grain", "vegetable"]));
    let receipt = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "ability_receipt"
                && event["result"]["source"]["source"]["source"]["card"] == "103332"
        })
        .expect("the crop has an actual occupation stock receipt");
    assert_eq!(receipt["result"]["from"]["kind"], "card_stock");
    assert_eq!(receipt["result"]["from"]["card"], "103332");
    assert!(receipt["result"]["from"]["activation_event_id"].is_u64());
    assert_eq!(receipt["result"]["goods"], json!({"vegetable":1}));
    let record = game.cli(&["record"]);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| {
                entry["command"]["type"] == "choose_effect"
                    && entry["command"]["effect"]["source_card"] == "103332"
            })
            .count(),
        1
    );
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "seed-trader-cli-undo"],
    );
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.observation["trace"], before["trace"]);
    assert_eq!(game.cli(&["record"]), before_record);
    game.restart();
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn z_mother_of_twins_normal_deal_pays_before_two_births_and_preserves_save_retry_undo_replay() {
    use agricola_core::{Deck, cards::CardId};
    let seed = (0..4096)
        .find(|&seed| {
            let game = agricola_core::Game::with_decks(seed, 0, vec![Deck::K, Deck::Z]).unwrap();
            let hand = game.observe(0).unwrap().cards.hand;
            hand.contains(&CardId::MotherOfTwins) && hand.contains(&CardId::Lover)
        })
        .expect("normal K/Z hand contains Mother of Twins and Lover");
    let plan = [
        ["day_laborer", "occupation"],
        ["day_laborer", "forest"],
        ["day_laborer", "occupation"],
    ];
    let mut game = Game::new_with_decks(seed, "k,z");
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("103336");
    game.settle();
    assert!(game.owned("103336"));
    game.drive_until(&plan, |view| second_turn(view, 3));
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    game.place("occupation");
    let lover_id = serde_json::to_value(CardId::Lover).unwrap();
    game.choose_card(lover_id.as_str().unwrap());
    game.drive_until(&plan, |view| {
        view["timing"]["choices"].as_array().is_some_and(|choices| {
            choices
                .iter()
                .any(|choice| choice["source_card"] == "103336")
        })
    });
    let food = inventory(&game.observation, "food");
    assert_eq!(
        food, 3,
        "the route pays Lover before offering the amendment"
    );
    let offer = game.observation["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == "103336")
        .unwrap();
    let key = serde_json::to_string(&offer["key"]).unwrap();
    let choose = [
        "choose-effect",
        "--player",
        "0",
        "--key",
        &key,
        "--id",
        "twins-cli-amendment",
    ];
    game.cli_apply_for(0, &choose);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &choose);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.drive_until(&plan, |view| {
        view["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| {
                event["boundary"].is_null()
                    && event["subject"]["type"] == "ability_payment"
                    && event["subject"]["source"]["source"]["source"]["card"] == "103336"
            })
    });
    assert_eq!(inventory(&game.observation, "food"), food - 3);
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "the actual payment body completes before either child is born"
    );
    assert!(
        !game.observation["trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| { event["stage"] == "family_grow_body" })
    );
    game.restart();
    game.drive_until(&plan, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    assert_eq!(inventory(&game.observation, "food"), food - 3);
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(game.observation["players"][0]["newborns"], json!([2, 3]));
    let births: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "family_grow_body")
        .collect();
    assert_eq!(births.len(), 1);
    assert_eq!(births[0]["family"]["newborn_workers"], json!([2, 3]));
    assert_eq!(
        births[0]["family"]["origin"],
        json!({"kind":"card_effect","source":lover_id})
    );
    assert_eq!(births[0]["family"]["requires_room"], false);
    let payments: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["subject"]["type"] == "ability_payment"
                && event["subject"]["source"]["source"]["source"]["card"] == "103336"
        })
        .collect();
    assert_eq!(payments.len(), 1);
    assert_eq!(payments[0]["subject"]["goods"], json!({"food":3}));
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
    let record = game.cli(&["record"]);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| {
                entry["command"]["type"] == "choose_effect"
                    && entry["command"]["effect"]["source_card"] == "103336"
            })
            .count(),
        1
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "twins-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.observation["trace"], before["trace"]);
    assert_eq!(game.cli(&["record"]), before_record);
    game.restart();
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn z_scarecrow_normal_deal_pays_for_two_stacks_save_retry_undo_replay_and_harvest() {
    fn first_turn(view: &Value, round: u8) -> bool {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    }

    fn plow(game: &mut Game) {
        game.place("plow_field");
        let plan = game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|action| action["type"] == "choose_farm" && action["plan"]["type"] == "plow")
            .expect("an ordinary connected field can be plowed")["plan"]
            .to_string();
        let id = format!("scarecrow-cli-plow-{}", game.observation["round"]);
        game.cli_apply_for(0, &["farm", "--player", "0", "--plan", &plan, "--id", &id]);
        game.settle();
    }

    let plan = [
        ["plow_field", "grain_seeds"],
        ["plow_field", "starting_player"],
        ["p5_wood_4", "grain_seeds"],
        ["sow_and_bake", "day_laborer"],
    ];
    let mut game = Game::new_with_decks(4, "e,z");
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!("103324"))
    );
    game.drive_until(&plan, |view| first_turn(view, 1));
    plow(&mut game);
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("grain_seeds");
    game.drive_until(&plan, |view| first_turn(view, 2));
    plow(&mut game);
    assert_eq!(
        game.observation["players"][0]["farm"]["cells"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|cell| cell["kind"] == "field" && cell["stacks"] == json!([]))
            .count(),
        2
    );
    game.drive_until(&plan, |view| second_turn(view, 2));
    game.place("starting_player");
    game.choose_card("103324");
    game.settle();
    assert!(game.owned("103324"));
    let activation = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == "103324")
        .expect("Scarecrow is played through its normal card body")["operation"]["event_id"]
        .clone();
    game.drive_until(&plan, |view| first_turn(view, 3));
    game.place("p5_wood_4");
    game.drive_until(&plan, |view| second_turn(view, 3));
    game.place("grain_seeds");
    game.drive_until(&plan, |view| first_turn(view, 4));
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let wood = inventory(&before, "wood");
    let grain = inventory(&before, "grain");
    assert_eq!(grain, 2);
    assert!(wood >= 1);
    game.place("sow_and_bake");
    let sow_plan = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_farm" && action["plan"]["type"] == "sow_with_scarecrow"
        })
        .expect("the normal sow action offers Scarecrow")["plan"]
        .clone();
    let cell = sow_plan["cell"].as_u64().unwrap() as usize;
    let serialized = sow_plan.to_string();
    let sow = [
        "farm",
        "--player",
        "0",
        "--plan",
        &serialized,
        "--id",
        "scarecrow-cli-sow",
    ];
    game.cli_apply_for(0, &sow);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &sow);
    assert_eq!(fs::read(&game.save).unwrap(), once);
    game.restart();
    game.drive_until(&plan, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    assert_eq!(inventory(&game.observation, "wood"), wood - 1);
    assert_eq!(inventory(&game.observation, "grain"), grain - 2);
    let fields = game.observation["players"][0]["farm"]["cells"]
        .as_array()
        .unwrap();
    assert_eq!(
        fields
            .iter()
            .filter(|field| field["kind"] == "field")
            .count(),
        2
    );
    let stacks = fields[cell]["stacks"].as_array().unwrap();
    assert_eq!(stacks.len(), 2);
    assert_ne!(stacks[0]["id"], stacks[1]["id"]);
    assert!(
        stacks
            .iter()
            .all(|stack| stack["crop"] == "grain" && stack["count"] == 3)
    );
    assert_eq!(
        fields
            .iter()
            .filter(|field| field["stacks"]
                .as_array()
                .is_some_and(|stacks| !stacks.is_empty()))
            .count(),
        1
    );
    let body = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["stage"] == "farm_body" && event["farm"]["plan"]["type"] == "sow_with_scarecrow"
        })
        .expect("Scarecrow has a completed sow body");
    assert_eq!(body["farm"]["cost"], json!({"grain":2,"wood":1}));
    assert_eq!(
        body["farm"]["sow_sources"],
        json!([{"source":{"kind":"physical","source":{"card":"103324","owner":0,"activation_event_id":activation}}}])
    );
    let result_stacks = body["farm"]["result"]["sow"]["stacks"].as_array().unwrap();
    assert_eq!(result_stacks.len(), 2);
    assert!(
        result_stacks
            .iter()
            .all(|source| source["kind"] == "farm" && source["cell"] == cell)
    );
    assert_ne!(result_stacks[0]["stack"], result_stacks[1]["stack"]);
    let record = game.cli(&["record"]);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["command"]["plan"] == sow_plan)
            .count(),
        1
    );
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "scarecrow-cli-undo"]);
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.observation["trace"], before["trace"]);
    assert_eq!(game.cli(&["record"]), before_record);
    game.restart();
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );

    game.place("sow_and_bake");
    game.cli_apply_for(
        0,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &serialized,
            "--id",
            "scarecrow-cli-sow-again",
        ],
    );
    game.drive_until(&plan, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    let planted = game.observation["players"][0]["farm"]["cells"][cell]["stacks"].clone();
    game.drive_until(&plan, |view| {
        inventory(view, "grain") == grain
            && view["players"][0]["farm"]["cells"][cell]["stacks"]
                .as_array()
                .is_some_and(|stacks| {
                    stacks.len() == 2 && stacks.iter().all(|stack| stack["count"] == 2)
                })
    });
    let receipts: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "crop_harvest"
                && event["result"]["source_player"] == 0
                && event["result"]["source"]["cell"] == cell
        })
        .collect();
    assert_eq!(receipts.len(), 2);
    for stack in planted.as_array().unwrap() {
        assert_eq!(
            receipts
                .iter()
                .filter(|receipt| {
                    receipt["result"]["source"]["stack"] == stack["id"]
                        && receipt["result"]["goods"] == json!({"grain":1})
                })
                .count(),
            1
        );
    }
    game.drive_until(&plan, |view| {
        view["phase"] == "feeding" && view["feeding"]["player"] == 0
    });
    game.restart();
    assert_eq!(
        canonical_replay_observation(game.cli(&["replay"])["observation"].clone()),
        canonical_replay_observation(game.observation.clone())
    );
}

#[test]
fn z_herald_normal_deal_private_reorder_receipt_save_retry_undo_reveal_and_replay() {
    use agricola_core::{Deck, cards::CardId};

    fn reject_unchanged(game: &mut Game, id: &str, command: Value) {
        let saved = fs::read(&game.save).unwrap();
        let response = game.request(json!({
            "id":id, "method":"apply", "viewer":command["player"], "command":command
        }));
        assert_eq!(response["ok"], false, "{id} must be rejected");
        assert!(
            fs::read(&game.save).unwrap() == saved,
            "{id} changed the save"
        );
        let current =
            game.request(json!({"id":"herald-rejected-state", "method":"observe", "player":0}));
        assert_eq!(current["ok"], true);
        assert!(
            current["result"] == game.observation,
            "{id} changed the live state"
        );
    }

    fn assert_replay(game: &mut Game, boundary: &str) {
        let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
        let live = canonical_replay_observation(game.observation.clone());
        assert!(
            replay == live,
            "Herald replay differs at {boundary}: viewer {}/{}, round {}/{}, phase {}/{}, work trace {}/{}, lifecycle trace {}/{}",
            replay["viewer"],
            live["viewer"],
            replay["round"],
            live["round"],
            replay["phase"],
            live["phase"],
            replay["trace"].as_array().unwrap().len(),
            live["trace"].as_array().unwrap().len(),
            replay["lifecycle_trace"].as_array().unwrap().len(),
            live["lifecycle_trace"].as_array().unwrap().len()
        );
    }

    let seed = (0..256)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, 0, vec![Deck::E, Deck::Z])
                .unwrap()
                .observe(0)
                .unwrap()
                .cards
                .hand
                .contains(&CardId::Herald)
        })
        .expect("bounded normal E/Z Herald deal");
    let plan = [["occupation", "day_laborer"], ["day_laborer", "fishing"]];
    let mut game = Game::new_with_decks(seed, "e,z");
    game.place("occupation");
    game.choose_card("103327");
    game.drive_until(&plan, |view| {
        view["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .contains(&json!("103327"))
    });
    assert!(!game.observation["pending"].is_null());
    assert!(game.observation["private_rounds"].is_null());
    let wood = inventory(&game.observation, "wood");
    reject_unchanged(
        &mut game,
        "herald-foreign-inspection",
        json!({
            "type":"inspect_future_rounds", "player":1, "source_card":"103327"
        }),
    );
    let inspect = [
        "inspect-future-rounds",
        "--source-card",
        "103327",
        "--player",
        "0",
        "--id",
        "herald-cli-inspect",
    ];
    game.cli_apply_for(0, &inspect);
    let inspected = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &inspect);
    assert!(
        fs::read(&game.save).unwrap() == inspected,
        "inspection retry rewrote the save"
    );
    game.restart();
    let expected = game.observation["private_rounds"].clone();
    assert_eq!(expected["source"]["source"]["card"], "103327");
    assert_eq!(expected["source"]["source"]["owner"], 0);
    assert!(expected["source"]["source"]["activation_event_id"].is_u64());
    assert_eq!(expected["round"], 1);
    assert_eq!(expected["access"], "stage_order");
    let schedule = expected["schedule"].as_array().unwrap();
    assert_eq!(schedule.len(), 13);
    assert_eq!(schedule[0]["round"], 2);
    assert_eq!(schedule[1]["round"], 3);
    assert_eq!(schedule[3]["round"], 5);
    for viewer in 1..5 {
        let foreign =
            game.request(json!({"id":"herald-other-viewer", "method":"observe", "player":viewer}));
        assert_eq!(foreign["ok"], true);
        assert!(
            foreign["result"]["private_rounds"].is_null(),
            "viewer {viewer} received the private schedule"
        );
        assert!(
            foreign["result"]["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|command| {
                    command["type"] != "inspect_future_rounds"
                        && command["type"] != "reorder_future_rounds"
                })
        );
    }
    reject_unchanged(
        &mut game,
        "herald-cannot-forget-inspection",
        json!({"type":"undo", "player":0}),
    );
    let mut positions: Vec<_> = schedule.iter().map(|card| card["round"].clone()).collect();
    positions.swap(0, 1);
    let order = json!({"expected":expected,"positions":positions});
    reject_unchanged(
        &mut game,
        "herald-foreign-order",
        json!({
            "type":"reorder_future_rounds", "player":1, "order":order
        }),
    );
    let mut cross_stage = order.clone();
    cross_stage["positions"].as_array_mut().unwrap().swap(0, 3);
    reject_unchanged(
        &mut game,
        "herald-cross-stage-order",
        json!({
            "type":"reorder_future_rounds", "player":0, "order":cross_stage
        }),
    );
    let serialized = order.to_string();
    let reorder = [
        "reorder-future-rounds",
        "--player",
        "0",
        "--order",
        &serialized,
        "--id",
        "herald-cli-order",
    ];
    game.cli_apply_for(0, &reorder);
    let reordered = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &reorder);
    assert!(
        fs::read(&game.save).unwrap() == reordered,
        "reorder retry rewrote the save"
    );
    game.restart();
    let next_space = schedule[1]["space"].clone();
    assert_eq!(
        game.observation["private_rounds"]["schedule"][0]["space"],
        next_space
    );
    assert_eq!(
        game.observation["private_rounds"]["schedule"][1]["space"],
        schedule[0]["space"]
    );
    reject_unchanged(
        &mut game,
        "herald-stale-order",
        json!({
            "type":"reorder_future_rounds", "player":0, "order":order
        }),
    );
    game.drive_until(&plan, |view| second_turn(view, 1));
    assert_eq!(inventory(&game.observation, "wood"), wood + 2);
    let receipts: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "immediate_card_receipt"
                && event["result"]["card"] == "103327"
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(
        receipts[0]["result"]["activation_event_id"],
        expected["source"]["source"]["activation_event_id"]
    );
    assert_eq!(receipts[0]["result"]["from"]["kind"], "general_stock");
    assert_eq!(receipts[0]["result"]["goods"], json!({"wood":2}));
    let record = game.cli(&["record"]);
    let decisions = record["commands"].as_array().unwrap();
    assert_eq!(
        decisions
            .iter()
            .filter(|entry| entry["command"]["type"] == "inspect_future_rounds")
            .count(),
        1
    );
    let permutations: Vec<_> = decisions
        .iter()
        .filter(|entry| entry["command"]["type"] == "reorder_future_rounds")
        .collect();
    assert_eq!(permutations.len(), 1);
    assert_eq!(permutations[0]["command"]["source_card"], "103327");
    assert_eq!(permutations[0]["command"]["positions"], order["positions"]);
    assert!(permutations[0]["command"].get("expected").is_none());
    assert!(permutations[0]["command"].get("order").is_none());
    let public = json!({"record":record,"trace":game.observation["trace"],"lifecycle_trace":game.observation["lifecycle_trace"]}).to_string();
    for card in schedule {
        let private_space = serde_json::to_string(&card["space"]).unwrap();
        assert!(
            !public.contains(&private_space),
            "an unrevealed round card leaked into public history"
        );
    }
    assert_replay(&mut game, "round one owner decision");
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    game.place("day_laborer");
    game.cli_apply_for(
        0,
        &[
            "undo",
            "--player",
            "0",
            "--id",
            "herald-cli-later-action-undo",
        ],
    );
    assert!(game.observation["players"] == before["players"]);
    assert!(game.observation["cards"] == before["cards"]);
    assert!(game.observation["private_rounds"] == before["private_rounds"]);
    assert!(game.observation["trace"] == before["trace"]);
    assert!(game.observation["lifecycle_trace"] == before["lifecycle_trace"]);
    assert!(game.cli(&["record"]) == before_record);
    game.restart();
    assert_replay(&mut game, "later action undone");
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    let revealed = game.observation["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == next_space)
        .expect("the Herald's newly ordered card actually opens in round two");
    assert_eq!(revealed["accumulation"], revealed["refill"]);
    assert!(
        game.observation["private_rounds"]["schedule"]
            .as_array()
            .unwrap()
            .iter()
            .all(|card| card["round"] != 2)
    );
    game.restart();
    assert_replay(&mut game, "round two actual reveal");
}

#[test]
fn z_sower_normal_deal_caps_actual_receipt_with_old_stock_save_retry_undo_and_replay() {
    fn first_turn(view: &Value, round: u8) -> bool {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    }

    fn sower_offer(view: &Value) -> bool {
        view["timing"]["choices"].as_array().is_some_and(|choices| {
            choices
                .iter()
                .any(|choice| choice["source_card"] == "103331")
        })
    }

    fn plow(game: &mut Game) {
        game.place("plow_field");
        let plan = game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|action| action["type"] == "choose_farm" && action["plan"]["type"] == "plow")
            .expect("an ordinary connected field can be plowed")["plan"]
            .to_string();
        let id = format!("sower-cli-plow-{}", game.observation["round"]);
        game.cli_apply_for(0, &["farm", "--player", "0", "--plan", &plan, "--id", &id]);
        game.settle();
    }

    fn reject_plan(game: &mut Game, id: &str, plan: Value) {
        let saved = fs::read(&game.save).unwrap();
        let response = game.request(json!({"id":id,"method":"apply","viewer":0,
            "command":{"type":"choose_farm","player":0,"room_costs":[],"plan":plan}}));
        assert_eq!(response["ok"], false, "{id} must be rejected");
        assert!(
            fs::read(&game.save).unwrap() == saved,
            "{id} changed the save"
        );
        let current =
            game.request(json!({"id":"sower-rejected-state","method":"observe","player":0}));
        assert_eq!(current["ok"], true);
        assert!(
            current["result"] == game.observation,
            "{id} changed the live state"
        );
    }

    fn assert_replay(game: &mut Game, boundary: &str) {
        let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
        let live = canonical_replay_observation(game.observation.clone());
        assert!(
            replay == live,
            "Sower replay differs at {boundary}: viewer {}/{}, round {}/{}, phase {}/{}, trace {}/{}, lifecycle {}/{}",
            replay["viewer"],
            live["viewer"],
            replay["round"],
            live["round"],
            replay["phase"],
            live["phase"],
            replay["trace"].as_array().unwrap().len(),
            live["trace"].as_array().unwrap().len(),
            replay["lifecycle_trace"].as_array().unwrap().len(),
            live["lifecycle_trace"].as_array().unwrap().len()
        );
    }

    let plan = [
        ["plow_field", "occupation"],
        ["plow_field", "grain_seeds"],
        ["grain_seeds", "starting_player"],
        ["occupation", "day_laborer"],
    ];
    let mut game = Game::new_with_decks(3316, "e,z");
    for card in ["103331", "101180", "101039"] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    plow(&mut game);
    game.drive_until(&plan, |view| second_turn(view, 1));
    game.place("occupation");
    game.choose_card("103331");
    game.drive_until(&plan, |view| first_turn(view, 2));
    plow(&mut game);
    game.drive_until(&plan, |view| second_turn(view, 2));
    game.place("grain_seeds");
    game.drive_until(&plan, |view| first_turn(view, 3));
    game.place("grain_seeds");
    game.drive_until(&plan, |view| second_turn(view, 3));
    assert_eq!(inventory(&game.observation, "grain"), 2);
    game.place("starting_player");
    game.choose_card("101039");
    game.drive_until(&plan, sower_offer);
    assert_eq!(inventory(&game.observation, "vegetable"), 1);
    game.cli_apply_for(
        0,
        &[
            "finish-timing",
            "--player",
            "0",
            "--id",
            "sower-keep-old-vegetable",
        ],
    );
    game.drive_until(&plan, |view| first_turn(view, 4));
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    assert_eq!(inventory(&before, "vegetable"), 1);
    assert_eq!(inventory(&before, "grain"), 1);
    let empty: Vec<_> = before["players"][0]["farm"]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, cell)| cell["kind"] == "field" && cell["stacks"] == json!([]))
        .map(|(cell, _)| cell)
        .collect();
    assert_eq!(empty.len(), 2);
    game.place("occupation");
    game.choose_card("101180");
    game.drive_until(&plan, sower_offer);
    assert_eq!(
        game.observation["timing"]["operation"]["target"],
        "goods-receive"
    );
    let receipt = game.observation["timing"]["operation"]["event_id"].clone();
    assert_eq!(inventory(&game.observation, "vegetable"), 2);
    let choice = game.observation["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == "103331")
        .unwrap();
    assert_eq!(
        choice["effect"],
        json!({"kind":"grant_action","action":{"kind":"sow","maximum_plantings":1,"crop":"vegetable"}})
    );
    let key = choice["key"].to_string();
    let grant = [
        "choose-effect",
        "--player",
        "0",
        "--key",
        &key,
        "--id",
        "sower-cli-grant",
    ];
    game.cli_apply_for(0, &grant);
    let granted_action = game.observation["pending"]["action_event_id"].clone();
    assert!(granted_action.is_u64());
    assert_ne!(granted_action, receipt);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &grant);
    assert!(
        fs::read(&game.save).unwrap() == once,
        "grant retry rewrote the save"
    );
    game.restart();
    assert_eq!(
        game.observation["pending"]["action_event_id"],
        granted_action
    );
    assert_replay(&mut game, "Sower grant after restart");
    game.settle();
    for (id, crop) in [("sower-grain-plan", "grain"), ("sower-wood-plan", "wood")] {
        reject_plan(
            &mut game,
            id,
            json!({"type":"sow","plantings":[
            {"site":{"kind":"farm_cell","cell":empty[0]},"crop":crop}]}),
        );
    }
    reject_plan(
        &mut game,
        "sower-old-stock-cannot-enlarge-receipt",
        json!({"type":"sow","plantings":[
        {"site":{"kind":"farm_cell","cell":empty[0]},"crop":"vegetable"},
        {"site":{"kind":"farm_cell","cell":empty[1]},"crop":"vegetable"}]}),
    );
    let sow_plan = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_farm"
                && command["plan"]["type"] == "sow"
                && command["plan"]["plantings"]
                    .as_array()
                    .is_some_and(|plantings| {
                        plantings.len() == 1 && plantings[0]["crop"] == "vegetable"
                    })
        })
        .expect("the actual vegetable receipt permits one ordinary planting")["plan"]
        .clone();
    let serialized = sow_plan.to_string();
    let sow = [
        "farm",
        "--player",
        "0",
        "--plan",
        &serialized,
        "--id",
        "sower-cli-sow",
    ];
    game.cli_apply_for(0, &sow);
    let planted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &sow);
    assert!(
        fs::read(&game.save).unwrap() == planted,
        "sowing retry rewrote the save"
    );
    game.restart();
    game.drive_until(&plan, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    assert_eq!(inventory(&game.observation, "vegetable"), 1);
    assert_eq!(inventory(&game.observation, "grain"), 1);
    let field_stacks: Vec<_> = game.observation["players"][0]["farm"]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|cell| cell["stacks"].as_array())
        .flatten()
        .collect();
    assert_eq!(field_stacks.len(), 1);
    assert_eq!(field_stacks[0]["crop"], "vegetable");
    assert_eq!(field_stacks[0]["count"], 2);
    let sow_body = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "farm_body" && event["farm"]["plan"] == sow_plan)
        .expect("the granted sow has an ordinary completed farm body");
    assert_eq!(sow_body["farm"]["cost"], json!({"vegetable":1}));
    assert_eq!(sow_body["operation"]["target"], "crop-sow");
    assert_eq!(sow_body["operation"]["parent_event_id"], granted_action);
    let received: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["operation"]["event_id"] == receipt
                && event["result"]["type"] == "immediate_card_receipt"
        })
        .collect();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0]["result"]["card"], "101180");
    assert_eq!(received[0]["result"]["goods"], json!({"vegetable":1}));
    let record = game.cli(&["record"]);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| {
                entry["command"]["type"] == "choose_effect"
                    && entry["command"]["effect"]["source_card"] == "103331"
            })
            .count(),
        1
    );
    assert_replay(&mut game, "completed Hobby Farmer action");
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "sower-cli-undo"]);
    assert!(
        game.observation["players"] == before["players"],
        "Undo did not restore the pre-receipt farm and stock"
    );
    assert!(game.observation["cards"] == before["cards"]);
    assert!(game.observation["trace"] == before["trace"]);
    assert!(game.observation["lifecycle_trace"] == before["lifecycle_trace"]);
    assert!(game.cli(&["record"]) == before_record);
    game.restart();
    assert_replay(&mut game, "Hobby Farmer action undone");
}

#[test]
fn z_dance_normal_deal_receives_before_nonzero_fee_at_zero_food_returns_retries_undoes_and_replays()
{
    fn first_turn(view: &Value, round: u8) -> bool {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    }

    fn assert_replay(game: &mut Game, boundary: &str) {
        let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
        let live = canonical_replay_observation(game.observation.clone());
        assert!(
            replay == live,
            "Dance Instructor replay differs at {boundary}: viewer {}/{}, round {}/{}, phase {}/{}, trace {}/{}, lifecycle {}/{}",
            replay["viewer"],
            live["viewer"],
            replay["round"],
            live["round"],
            replay["phase"],
            live["phase"],
            replay["trace"].as_array().unwrap().len(),
            live["trace"].as_array().unwrap().len(),
            replay["lifecycle_trace"].as_array().unwrap().len(),
            live["lifecycle_trace"].as_array().unwrap().len()
        );
    }

    let plan = [["occupation", "grain_seeds"]; 4];
    let mut game = Game::new_with_decks(69, "e,z");
    for card in ["103334", "101218", "101197", "101156"] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    for (round, card) in [(1, "101218"), (2, "101197"), (3, "101156")] {
        game.drive_until(&plan, |view| first_turn(view, round));
        game.place("occupation");
        game.choose_card(card);
        game.drive_until(&plan, |view| {
            view["pending"].is_null() && view["lifecycle"].is_null()
        });
        assert!(game.owned(card));
    }
    game.drive_until(&plan, |view| first_turn(view, 4));
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    assert_eq!(inventory(&before, "food"), 0);
    assert_eq!(before["cards"]["owned"][0].as_array().unwrap().len(), 3);
    game.place("occupation");
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| { command["type"] == "choose_card" && command["card"] == "103334" }),
        "the before-payment receipt makes the nonzero-fee play affordable"
    );
    let choose = [
        "choose-card",
        "--player",
        "0",
        "--card",
        "103334",
        "--id",
        "dance-cli-play",
    ];
    game.cli_apply_for(0, &choose);
    let selected = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &choose);
    assert!(
        fs::read(&game.save).unwrap() == selected,
        "selection retry rewrote the save"
    );
    game.restart();
    game.drive_until(&plan, |view| {
        view["lifecycle"]["operation"]["target"] == "goods-receive"
            && view["lifecycle"]["boundary"].is_null()
            && view["lifecycle"]["subject"]["type"] == "self_before_payment_receipt"
    });
    assert_eq!(inventory(&game.observation, "food"), 0);
    let source = game.observation["lifecycle"]["subject"]["source"].clone();
    assert_eq!(source["player"], 0);
    assert_eq!(source["card"], "103334");
    assert!(source["card_play_event_id"].is_u64());
    assert_eq!(
        game.observation["lifecycle"]["subject"]["goods"],
        json!({"food":4})
    );
    assert!(!game.owned("103334"));
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!("103334"))
    );
    let receive = ["advance", "--id", "dance-cli-food-body"];
    game.cli_apply_for(0, &receive);
    assert_eq!(inventory(&game.observation, "food"), 4);
    let received_save = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &receive);
    assert!(
        fs::read(&game.save).unwrap() == received_save,
        "receipt retry changed the save"
    );
    assert_eq!(inventory(&game.observation, "food"), 4);
    game.restart();
    game.drive_until(&plan, |view| {
        view["pending"]["next_stage"] == "card_payment_body" && view["lifecycle"].is_null()
    });
    assert_eq!(inventory(&game.observation, "food"), 4);
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    let receipts: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "self_before_payment_receipt"
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["result"]["source"], source);
    assert_eq!(
        receipts[0]["operation"]["parent_event_id"],
        source["card_play_event_id"]
    );
    assert_eq!(receipts[0]["result"]["goods"], json!({"food":4}));
    game.cli_apply_for(0, &["advance", "--id", "dance-cli-fee-body"]);
    assert_eq!(inventory(&game.observation, "food"), 3);
    game.restart();
    game.drive_until(&plan, |view| view["pending"]["next_stage"] == "card_after");
    assert_eq!(
        game.observation["pending"]["card"]["result"]["returned_to_own_hand"],
        true
    );
    assert!(!game.owned("103334"));
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!("103334"))
    );
    assert!(
        game.observation["cards"]["owned"][0] == before["cards"]["owned"][0],
        "the returned occupation must not remain owned"
    );
    assert!(game.observation["cards"]["hand_counts"] == before["cards"]["hand_counts"]);
    game.drive_until(&plan, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    assert_eq!(inventory(&game.observation, "food"), 3);
    let owner = game.request(json!({"id":"dance-owner-hand","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    assert!(owner["result"]["cards"]["hand"] == before["cards"]["hand"]);
    assert!(owner["result"]["cards"]["owned"][0] == before["cards"]["owned"][0]);
    for viewer in 1..5 {
        let foreign =
            game.request(json!({"id":"dance-foreign-hand","method":"observe","player":viewer}));
        assert_eq!(foreign["ok"], true);
        assert!(
            foreign["result"]["cards"]["hand"]
                .as_array()
                .unwrap()
                .iter()
                .all(|card| card != "103334")
        );
        assert!(foreign["result"]["cards"]["owned"][0] == before["cards"]["owned"][0]);
    }
    let record = game.cli(&["record"]);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| {
                entry["command"]["type"] == "choose_card" && entry["command"]["card"] == "103334"
            })
            .count(),
        1
    );
    assert_replay(&mut game, "completed returned occupation");
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", "dance-cli-undo"]);
    assert!(
        game.observation["players"] == before["players"],
        "Undo did not restore the pre-play inventory and workers"
    );
    assert!(game.observation["cards"] == before["cards"]);
    assert!(game.observation["trace"] == before["trace"]);
    assert!(game.observation["lifecycle_trace"] == before["lifecycle_trace"]);
    assert!(game.cli(&["record"]) == before_record);
    game.restart();
    assert_replay(&mut game, "returned occupation undone");

    game.place("occupation");
    game.cli_apply_for(
        0,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            "103334",
            "--id",
            "dance-cli-replay-after-undo",
        ],
    );
    game.drive_until(&plan, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    assert_eq!(inventory(&game.observation, "food"), 3);
    assert!(game.observation["cards"]["owned"][0] == before["cards"]["owned"][0]);
    game.restart();
    assert_replay(&mut game, "played again after Undo");
}

#[test]
fn z_mail_normal_deal_holds_original_goods_delivers_once_at_home_and_restores_earlier_receipts_on_undo()
 {
    fn stock(view: &Value, player: usize, good: &str) -> u64 {
        view["players"][player]["inventory"][good]
            .as_u64()
            .unwrap_or(0)
    }

    fn second_turn_for(view: &Value, player: usize) -> bool {
        view["round"] == 1
            && view["phase"] == "work"
            && view["current_player"] == player
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
            && !view["players"][player]["workers"][0].is_null()
            && view["players"][player]["workers"][1].is_null()
    }

    fn assert_replay(game: &mut Game, boundary: &str) {
        let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
        let live = canonical_replay_observation(game.observation.clone());
        assert!(
            replay == live,
            "Mail Coach replay differs at {boundary}: viewer {}/{}, round {}/{}, phase {}/{}, trace {}/{}, lifecycle {}/{}",
            replay["viewer"],
            live["viewer"],
            replay["round"],
            live["round"],
            replay["phase"],
            live["phase"],
            replay["trace"].as_array().unwrap().len(),
            live["trace"].as_array().unwrap().len(),
            replay["lifecycle_trace"].as_array().unwrap().len(),
            live["lifecycle_trace"].as_array().unwrap().len()
        );
    }

    let plan = [
        ["occupation", "grain_seeds"],
        ["grain_seeds", "day_laborer"],
    ];
    let mut game = Game::new_with_decks(4, "e,z");
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!("103329"))
    );
    game.place("occupation");
    game.choose_card("103329");
    game.drive_until(&plan, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
    assert!(game.owned("103329"));
    let activation = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == "103329")
        .unwrap()["operation"]["event_id"]
        .clone();
    assert_eq!(game.observation["current_player"], 1);
    let food_before = stock(&game.observation, 1, "food");
    game.place("forest");
    assert_eq!(stock(&game.observation, 1, "wood"), 0);
    let forest = game.observation["deferred_action_receipts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|receipt| receipt["player"] == 1)
        .expect("forest goods are publicly held")
        .clone();
    assert_eq!(
        forest["driver"],
        json!({"kind":"physical","source":{"card":"103329","owner":0,"activation_event_id":activation}})
    );
    assert_eq!(forest["cause"]["player"], 1);
    assert!(forest["cause"]["action_event_id"].is_u64());
    assert!(forest["cause"]["work_turn_event_id"].is_u64());
    assert_eq!(forest["bundles"].as_array().unwrap().len(), 1);
    let bundle = forest["bundles"][0].clone();
    assert_eq!(bundle["goods"], json!({"wood":3}));
    assert_eq!(
        bundle["from"],
        json!({"kind":"action_space","space":"forest"})
    );
    assert_eq!(bundle["cause"]["space"], "forest");
    assert_eq!(
        bundle["cause"]["event_id"],
        forest["cause"]["action_event_id"]
    );
    let take = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["actor"] == 1 && event["stage"] == "goods_take_after")
        .unwrap();
    assert_eq!(take["goods"], forest["bundles"]);
    let held = game.observation["deferred_action_receipts"].clone();
    let private_hands: Vec<_> = (0..5)
        .map(|viewer| {
            let view =
                game.request(json!({"id":"mail-private-hands","method":"observe","player":viewer}));
            assert_eq!(view["ok"], true);
            assert!(
                view["result"]["deferred_action_receipts"] == held,
                "held action goods must be equally public to viewer {viewer}"
            );
            view["result"]["cards"]["hand"].clone()
        })
        .collect();
    game.restart();
    assert_replay(&mut game, "opponent forest goods held");
    game.drive_until(&plan, |view| second_turn_for(view, 1));
    assert_eq!(stock(&game.observation, 0, "grain"), 1);
    assert!(
        game.observation["deferred_action_receipts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|receipt| receipt["player"] != 0),
        "the driver's own action goods are immediate"
    );
    assert_eq!(stock(&game.observation, 1, "wood"), 0);
    assert!(
        !game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| {
                command["type"] == "place" && command["space"] == "build_rooms_or_stables"
            }),
        "held forest wood cannot pay for a stable"
    );
    game.place("fishing");
    assert_eq!(stock(&game.observation, 1, "food"), food_before + 1);
    assert_eq!(stock(&game.observation, 1, "wood"), 0);
    assert!(
        game.observation["deferred_action_receipts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|receipt| receipt == &forest)
    );
    game.drive_until(&plan, |view| second_turn_for(view, 4));
    let before_last = game.observation.clone();
    let record_before_last = game.cli(&["record"]);
    assert!(
        !before_last["deferred_action_receipts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let last = [
        "place",
        "--player",
        "4",
        "--worker",
        "1",
        "--space",
        "p5_wood_4",
        "--id",
        "mail-cli-last-placement",
    ];
    game.cli_apply_for(4, &last);
    let placed = fs::read(&game.save).unwrap();
    game.cli_apply_for(4, &last);
    assert!(
        fs::read(&game.save).unwrap() == placed,
        "placement retry changed the save"
    );
    game.restart();
    game.drive_until(&plan, |view| {
        view["phase"] == "return_home"
            && view["lifecycle"]["operation"]["event_id"] == bundle["receive_event_id"]
            && view["lifecycle"]["boundary"] == "before"
    });
    assert!(
        game.observation["players"]
            .as_array()
            .unwrap()
            .iter()
            .all(|player| {
                player["workers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(Value::is_null)
            })
    );
    assert_eq!(
        game.observation["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| {
                event["operation"]["target"] == "worker-return" && event["boundary"].is_null()
            })
            .count(),
        10
    );
    assert_eq!(stock(&game.observation, 1, "wood"), 0);
    assert_eq!(game.observation["lifecycle"]["subject"]["receipt"], forest);
    assert_eq!(
        game.observation["lifecycle"]["subject"]["bundle_id"],
        bundle["bundle_id"]
    );
    game.restart();
    game.cli_apply_for(4, &["advance", "--id", "mail-cli-home-before"]);
    assert_eq!(stock(&game.observation, 1, "wood"), 0);
    let receive = ["advance", "--id", "mail-cli-home-body"];
    game.cli_apply_for(4, &receive);
    assert_eq!(stock(&game.observation, 1, "wood"), 3);
    let received = fs::read(&game.save).unwrap();
    game.cli_apply_for(4, &receive);
    assert!(
        fs::read(&game.save).unwrap() == received,
        "returning-home receipt retry rewrote the save"
    );
    assert_eq!(stock(&game.observation, 1, "wood"), 3);
    game.restart();
    game.drive_until(&plan, |view| {
        view["deferred_action_receipts"]
            .as_array()
            .unwrap()
            .is_empty()
    });
    assert_eq!(game.observation["phase"], "return_home");
    assert_eq!(stock(&game.observation, 1, "wood"), 3);
    let deliveries: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"]["event_id"] == bundle["receive_event_id"])
        .collect();
    let body: Vec<_> = deliveries
        .iter()
        .filter(|event| event["boundary"].is_null())
        .collect();
    assert_eq!(body.len(), 1);
    assert_eq!(body[0]["result"]["type"], "deferred_action_receipt");
    assert_eq!(body[0]["result"]["receipt"], forest);
    assert_eq!(body[0]["result"]["bundle_id"], bundle["bundle_id"]);
    assert!(
        deliveries
            .iter()
            .all(|event| event["operation"]["parent_event_id"]
                == forest["cause"]["action_event_id"]
                && event["action_cause"] == forest["cause"])
    );
    game.cli_apply_for(4, &["undo", "--player", "4", "--id", "mail-cli-undo-last"]);
    assert!(game.observation["players"] == before_last["players"]);
    assert!(game.observation["cards"] == before_last["cards"]);
    assert!(game.observation["trace"] == before_last["trace"]);
    assert!(game.observation["lifecycle_trace"] == before_last["lifecycle_trace"]);
    assert!(
        game.observation["deferred_action_receipts"] == before_last["deferred_action_receipts"],
        "Undo must restore still-held goods from earlier players' actions"
    );
    assert!(game.cli(&["record"]) == record_before_last);
    assert_eq!(stock(&game.observation, 1, "wood"), 0);
    game.restart();
    assert_replay(
        &mut game,
        "final placement undone with earlier receipts held",
    );
    game.cli_apply_for(
        4,
        &[
            "place",
            "--player",
            "4",
            "--worker",
            "1",
            "--space",
            "p5_wood_4",
            "--id",
            "mail-cli-last-placement-again",
        ],
    );
    game.drive_until(&plan, |view| {
        view["round"] == 2
            && view["phase"] == "work"
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
    });
    assert!(
        game.observation["deferred_action_receipts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(stock(&game.observation, 1, "wood"), 3);
    let delivered: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"]["event_id"] == bundle["receive_event_id"])
        .collect();
    assert_eq!(
        delivered
            .iter()
            .map(|event| event["boundary"].clone())
            .collect::<Vec<_>>(),
        vec![json!("before"), Value::Null, json!("after")]
    );
    for (viewer, hand) in private_hands.iter().enumerate() {
        let view =
            game.request(json!({"id":"mail-home-private-hand","method":"observe","player":viewer}));
        assert_eq!(view["ok"], true);
        assert!(
            view["result"]["cards"]["hand"] == *hand,
            "returning-home goods changed viewer {viewer}'s private hand"
        );
    }
    game.restart();
    assert_replay(&mut game, "round two after frozen returning-home delivery");
}
