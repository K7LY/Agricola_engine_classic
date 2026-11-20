#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const INSTRUCTOR: &str = "105004";
const LOVER: &str = "101291";
const FILLER: &[&str] = &[
    "grain_seeds",
    "clay_pit",
    "p5_reed_stone_wood",
    "p5_wood_4",
    "p5_clay_3",
    "p5_build_room_or_traveling_players",
    "forest",
    "reed_bank",
    "day_laborer",
    "fishing",
    "starting_player",
];

fn reserved(round: u64) -> &'static [&'static str] {
    match round {
        1 => &[
            "occupation",
            "day_laborer",
            "starting_player",
            "reed_bank",
            "p5_wood_4",
            "grain_seeds",
        ],
        2 => &["occupation", "forest", "reed_bank", "p5_wood_4"],
        3 => &["occupation", "forest", "build_rooms_or_stables"],
        _ => &["family_growth_then_minor", "day_laborer", "fishing"],
    }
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
                let reserved = reserved(game.observation["round"].as_u64().unwrap());
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && FILLER.contains(&action["space"].as_str().unwrap())
                        && !reserved.contains(&action["space"].as_str().unwrap())
                })
            })
            .unwrap_or_else(|| {
                panic!(
                    "Ski Instructor route stopped: round={}, player={}, pending={}, lifecycle={}",
                    game.observation["round"],
                    game.observation["decision_player"],
                    game.observation["pending"],
                    game.observation["lifecycle"]
                )
            })
            .clone();
        game.apply(command);
    }
    panic!("Ski Instructor continuation exceeded its bound");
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
    let response =
        game.request(json!({"id":"instructor-owner-view","method":"observe","player":0}));
    assert_eq!(response["ok"], true, "{response}");
    response["result"].clone()
}

fn offer(view: &Value) -> Option<Value> {
    view["timing"]["choices"]
        .as_array()?
        .iter()
        .find(|choice| choice["source_card"] == INSTRUCTOR)
        .cloned()
}

fn transfers(view: &Value) -> Vec<&Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "growth_food_transfer"
        })
        .collect()
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert_eq!(
        replay, live,
        "Ski Instructor public replay changed the observation"
    );
}

fn choose_card(game: &mut Game, player: usize, card: &str) {
    game.apply(
        json!({"type":"choose_card","player":player,"card":card,"cost":{"kind":"resources"}}),
    );
}

fn play_lover(game: &mut Game, activation: &Value) -> Value {
    game.place("occupation");
    choose_card(game, 1, LOVER);
    drive_until(game, |view| offer(view).is_some());
    let choice = offer(&game.observation).unwrap();
    assert_eq!(choice["source_activation_event_id"], *activation);
    assert_eq!(choice["key"]["instance_id"], *activation);
    assert_eq!(choice["key"]["ability_index"], 0);
    assert_eq!(choice["execution"], "mandatory");
    assert_eq!(
        choice["effect"],
        json!({"kind":"collect_growth_food","payer":1})
    );
    let growth = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["actor"] == 1 && event["stage"] == "family_grow_body")
        .unwrap();
    assert_eq!(growth["family"]["before_count"], 2);
    assert_eq!(growth["family"]["after_count"], 3);
    assert_eq!(growth["family"]["newborn_workers"], json!([2]));
    assert_eq!(
        growth["family"]["origin"],
        json!({"kind":"card_effect","source":LOVER})
    );
    assert_eq!(game.observation["timing"]["operation"], growth["operation"]);
    assert_eq!(game.observation["timing"]["boundary"], "after");
    assert_eq!(game.observation["timing"]["player"], 0);
    assert_eq!(transfers(&game.observation).len(), 0);
    choice
}

fn open_fee(game: &mut Game, choice: &Value, activation: &Value, suffix: &str) -> (Value, Value) {
    let before = game.observation.clone();
    let owner_food = stock(&before, 0, "food");
    let payer_food = stock(&before, 1, "food");
    let key = choice["key"].to_string();
    let choose_id = format!("instructor-choose-{suffix}");
    let choose = [
        "choose-effect",
        "--player",
        "0",
        "--key",
        &key,
        "--id",
        &choose_id,
    ];
    game.restart();
    game.cli_apply_for(0, &choose);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &choose);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        accepted,
        "fee choice retry changed save"
    );
    game.restart();
    drive_until(game, |view| {
        view["lifecycle"]["subject"]["type"] == "growth_food_fee"
            && view["lifecycle"]["boundary"].is_null()
    });
    assert_eq!(stock(&game.observation, 0, "food"), owner_food);
    assert_eq!(stock(&game.observation, 1, "food"), payer_food);
    assert!(transfers(&game.observation).is_empty());
    let lifecycle = &game.observation["lifecycle"];
    assert_eq!(lifecycle["actor"], 0);
    let operation = lifecycle["operation"].clone();
    let source = lifecycle["subject"]["source"].clone();
    assert_eq!(lifecycle["subject"]["payer"], 1);
    assert_eq!(source["source"]["source"]["card"], INSTRUCTOR);
    assert_eq!(
        source["source"]["source"]["activation_event_id"],
        *activation
    );
    assert_eq!(source["key"], choice["key"]);
    assert_eq!(
        source["trigger_event_id"],
        before["timing"]["operation"]["event_id"]
    );
    assert_eq!(operation["target"], "goods-receive");
    assert_eq!(operation["parent_event_id"], source["trigger_event_id"]);
    (operation, source)
}

fn pay(game: &mut Game, choice: &Value, activation: &Value, suffix: &str) {
    let before = game.observation.clone();
    let owner_food = stock(&before, 0, "food");
    let payer_food = stock(&before, 1, "food");
    let paid_food = payer_food.min(1);
    let begging = 1 - paid_food;
    let prior_begging = before["players"][1]["begging"].as_u64().unwrap();
    let (operation, source) = open_fee(game, choice, activation, suffix);
    assert_eq!(game.observation["lifecycle"]["requires_choice"], false);
    game.restart();
    let body_id = format!("instructor-body-{suffix}");
    let body = ["advance", "--id", &body_id];
    game.cli_apply_for(0, &body);
    assert_eq!(stock(&game.observation, 0, "food"), owner_food + 1);
    assert_eq!(stock(&game.observation, 1, "food"), payer_food - paid_food);
    assert_eq!(
        game.observation["players"][1]["begging"],
        prior_begging + begging
    );
    let paid = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &body);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        paid,
        "fee Body retry changed save"
    );
    game.restart();
    drive_until(game, stable);
    let bodies = transfers(&game.observation);
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["operation"], operation);
    assert_eq!(bodies[0]["actor"], 0);
    let result = &bodies[0]["result"];
    assert_eq!(result["source"], source);
    assert_eq!(result["payer"], 1);
    assert_eq!(result["paid"], paid_food);
    assert_eq!(result["begging"], begging);
    assert_eq!(
        result["from"],
        if paid_food == 1 {
            json!({"kind":"player_stock","player":1})
        } else {
            json!({"kind":"general_stock"})
        }
    );
    assert_eq!(result["goods"], json!({"food":1}));
    let events: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"] == operation)
        .collect();
    let before = events
        .iter()
        .position(|event| event["boundary"] == "before")
        .unwrap();
    let body = events
        .iter()
        .position(|event| event["boundary"].is_null())
        .unwrap();
    let after = events
        .iter()
        .position(|event| event["boundary"] == "after")
        .unwrap();
    assert!(before < body && body < after);
    let record = game.cli(&["record"]);
    let choices: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "choose_effect")
        .collect();
    assert_eq!(choices.len(), 1);
    assert_eq!(
        choices[0]["command"]["effect"],
        json!({"kind":"ability","source_card":INSTRUCTOR,"ability_index":0})
    );
    assert!(choices[0]["command"].get("key").is_none());
    game.restart();
    assert_replay(game);
}

fn assert_undo(game: &mut Game, before: &Value, record: &Value, id: &str) {
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", id]);
    let restored = owner_view(game);
    for field in [
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "pending",
        "timing",
    ] {
        assert_eq!(restored[field], before[field], "Undo changed {field}");
    }
    assert_eq!(game.cli(&["record"]), *record);
    game.restart();
    assert_replay(game);
}

fn normal_deal_at_other_growth_turn() -> (Game, Value) {
    normal_deal_at_other_growth_turn_with_actions(["day_laborer", "p5_wood_4"])
}

fn normal_deal_at_other_growth_turn_with_actions(actions: [&str; 2]) -> (Game, Value) {
    let mut game = Game::new_with_decks(10, "k,o");
    for (player, card) in [(0, INSTRUCTOR), (1, LOVER)] {
        let hand = game.request(
            json!({"id":format!("instructor-hand-{player}"),"method":"observe","player":player}),
        );
        assert_eq!(hand["ok"], true);
        assert!(
            hand["result"]["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card)),
            "normal K/O deal lacks {card} for player {player}"
        );
    }
    turn(&mut game, 1, 0, 0);
    let initial_food = stock(&game.observation, 0, "food");
    let before_play = owner_view(&mut game);
    let before_record = game.cli(&["record"]);
    game.place("occupation");
    choose_card(&mut game, 0, INSTRUCTOR);
    drive_until(&mut game, stable);
    assert_eq!(stock(&game.observation, 0, "food"), initial_food);
    assert_undo(
        &mut game,
        &before_play,
        &before_record,
        "instructor-undo-play",
    );
    game.place("occupation");
    choose_card(&mut game, 0, INSTRUCTOR);
    drive_until(&mut game, stable);
    let owner = owner_view(&mut game);
    assert!(
        owner["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .contains(&json!(INSTRUCTOR))
    );
    let plays: Vec<_> = owner["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == INSTRUCTOR)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({}));
    let activation = plays[0]["operation"]["event_id"].clone();
    turn(&mut game, 1, 1, 0);
    game.place(actions[0]);
    turn(&mut game, 1, 0, 1);
    game.place("starting_player");
    turn(&mut game, 1, 1, 1);
    game.place(actions[1]);
    turn(&mut game, 2, 0, 0);
    game.place("forest");
    turn(&mut game, 2, 1, 0);
    (game, activation)
}

#[test]
fn ski_instructor_normal_k_o_deal_preserves_fee_body_retry_replay_undo_and_owner_retirement() {
    let (mut game, activation) = normal_deal_at_other_growth_turn();
    let choice = play_lover(&mut game, &activation);
    assert_eq!(stock(&game.observation, 1, "food"), 1);
    pay(&mut game, &choice, &activation, "paid");
    let saved = fs::read(&game.save).unwrap();
    let record = game.cli(&["record"]);
    let rejected = game.request(json!({
        "id":"instructor-growth-undo-barrier", "method":"apply", "viewer":1,
        "command":{"type":"undo","player":1}
    }));
    assert_eq!(rejected["ok"], false);
    assert_eq!(
        rejected["error"],
        "only the latest actor's attempt can be undone before another player's choice"
    );
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    assert_eq!(game.cli(&["record"]), record);
    turn(&mut game, 2, 0, 1);
    game.place("reed_bank");
    turn(&mut game, 3, 0, 0);
    game.place("forest");
    turn(&mut game, 3, 0, 1);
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
        .expect("ordinary wood and reed must buy one room")
        .clone();
    game.apply(room);
    drive_until(&mut game, stable);
    let growth_round = (4..=7)
        .find(|&round| {
            turn(&mut game, round, 0, 0);
            if game.observation["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| {
                    action["type"] == "place" && action["space"] == "family_growth_then_minor"
                })
            {
                true
            } else {
                game.place("day_laborer");
                turn(&mut game, round, 0, 1);
                game.place("fishing");
                false
            }
        })
        .expect("normal family growth must reveal by round seven");
    assert!((5..=7).contains(&growth_round));
    let before_retirement = owner_view(&mut game);
    let retirement_record = game.cli(&["record"]);
    game.place("family_growth_then_minor");
    drive_until(&mut game, stable);
    let retired = owner_view(&mut game);
    assert_eq!(
        retired["players"][0]["workers"].as_array().unwrap().len(),
        3
    );
    assert!(
        retired["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .contains(&json!(INSTRUCTOR))
    );
    assert_eq!(
        retired["cards"]["owned"][0],
        before_retirement["cards"]["owned"][0]
    );
    assert_eq!(transfers(&retired).len(), 1);
    assert!(offer(&retired).is_none());
    game.restart();
    assert_replay(&mut game);
    assert_undo(
        &mut game,
        &before_retirement,
        &retirement_record,
        "instructor-undo-retirement",
    );
    game.place("family_growth_then_minor");
    drive_until(&mut game, stable);
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(transfers(&game.observation).len(), 1);
    game.restart();
    assert_replay(&mut game);
}

#[test]
fn ski_instructor_normal_deal_borrows_the_fee_from_general_stock_when_lover_spends_all_food() {
    let (mut game, activation) = normal_deal_at_other_growth_turn();
    game.place("occupation");
    choose_card(&mut game, 1, "101301");
    drive_until(&mut game, stable);
    assert_eq!(stock(&game.observation, 1, "food"), 5);
    turn(&mut game, 2, 1, 1);
    game.place("p5_wood_4");
    turn(&mut game, 3, 1, 0);
    let choice = play_lover(&mut game, &activation);
    assert_eq!(stock(&game.observation, 1, "food"), 0);
    pay(&mut game, &choice, &activation, "begged");
}

fn fund_with_grain(game: &mut Game, id: &str) {
    let convert = [
        "convert-raw",
        "--player",
        "1",
        "--good",
        "grain",
        "--amount",
        "1",
        "--id",
        id,
    ];
    game.cli_apply_for(1, &convert);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(1, &convert);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        accepted,
        "funding retry changed save"
    );
    game.restart();
    drive_until(game, |view| {
        view["lifecycle"]["subject"]["type"] == "growth_food_fee"
            && view["lifecycle"]["boundary"].is_null()
            && stock(view, 1, "food") == 1
    });
    assert_eq!(stock(&game.observation, 1, "grain"), 0);
    assert!(transfers(&game.observation).is_empty());
}

#[test]
fn ski_instructor_normal_deal_allows_payer_funding_and_undo_after_the_owner_selects_the_fee() {
    let (mut game, activation) =
        normal_deal_at_other_growth_turn_with_actions(["grain_seeds", "day_laborer"]);
    assert_eq!(stock(&game.observation, 1, "grain"), 1);
    game.place("occupation");
    choose_card(&mut game, 1, "101301");
    drive_until(&mut game, stable);
    turn(&mut game, 2, 1, 1);
    game.place("p5_wood_4");
    turn(&mut game, 3, 1, 0);
    let choice = play_lover(&mut game, &activation);
    assert_eq!(stock(&game.observation, 1, "food"), 0);
    assert_eq!(stock(&game.observation, 1, "grain"), 1);
    let (operation, source) = open_fee(&mut game, &choice, &activation, "funded");
    assert_eq!(game.observation["decision_player"], 1);
    assert_eq!(game.observation["lifecycle"]["requires_choice"], true);
    let conversion = json!({"type":"convert_raw","player":1,"good":"grain","amount":1});
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .contains(&conversion)
    );
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "advance")
    );
    let funding = game.observation.clone();
    let record = game.cli(&["record"]);
    let owner_food = stock(&funding, 0, "food");
    let begging = funding["players"][1]["begging"].clone();
    let saved = fs::read(&game.save).unwrap();
    for foreign in [0, 2] {
        let observed = game.request(json!({"id":format!("instructor-funding-observe-{foreign}"),"method":"observe","player":foreign}));
        assert_eq!(observed["ok"], true);
        assert_eq!(observed["result"]["decision_player"], 1);
        assert_eq!(observed["result"]["legal_actions"], json!([]));
        let rejected = game.request(json!({
            "id":format!("instructor-foreign-funding-{foreign}"),"method":"apply","viewer":foreign,
            "command":{"type":"convert_raw","player":foreign,"good":"grain","amount":1}
        }));
        assert_eq!(rejected["ok"], false);
        assert_eq!(fs::read(&game.save).unwrap(), saved);
    }
    game.restart();
    fund_with_grain(&mut game, "instructor-funding-first");
    assert_eq!(game.observation["lifecycle"]["operation"], operation);
    assert_eq!(game.observation["lifecycle"]["subject"]["source"], source);
    assert_eq!(stock(&game.observation, 0, "food"), owner_food);
    assert_eq!(game.observation["players"][1]["begging"], begging);
    assert_eq!(game.observation["undo_available_for"], 1);
    game.cli_apply_for(
        1,
        &["undo", "--player", "1", "--id", "instructor-undo-funding"],
    );
    for field in [
        "players",
        "cards",
        "trace",
        "lifecycle_trace",
        "lifecycle",
        "pending",
        "timing",
        "decision_player",
    ] {
        assert_eq!(
            game.observation[field], funding[field],
            "funding Undo changed {field}"
        );
    }
    assert_eq!(
        game.observation["players"][1]["workers"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(game.cli(&["record"]), record);
    game.restart();
    assert_replay(&mut game);
    fund_with_grain(&mut game, "instructor-funding-again");
    game.restart();
    let body = ["advance", "--id", "instructor-funded-fee-body"];
    game.cli_apply_for(1, &body);
    assert_eq!(stock(&game.observation, 0, "food"), owner_food + 1);
    assert_eq!(stock(&game.observation, 1, "food"), 0);
    assert_eq!(game.observation["players"][1]["begging"], begging);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(1, &body);
    assert_eq!(fs::read(&game.save).unwrap(), accepted);
    game.restart();
    drive_until(&mut game, stable);
    let bodies = transfers(&game.observation);
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["operation"], operation);
    assert_eq!(bodies[0]["actor"], 0);
    assert_eq!(bodies[0]["result"]["source"], source);
    assert_eq!(bodies[0]["result"]["payer"], 1);
    assert_eq!(bodies[0]["result"]["paid"], 1);
    assert_eq!(bodies[0]["result"]["begging"], 0);
    assert_eq!(
        bodies[0]["result"]["from"],
        json!({"kind":"player_stock","player":1})
    );
    assert_eq!(bodies[0]["result"]["goods"], json!({"food":1}));
    let record = game.cli(&["record"]);
    let funding_commands: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "convert_raw")
        .collect();
    assert_eq!(funding_commands.len(), 1);
    assert_eq!(funding_commands[0]["command"], conversion);
    game.restart();
    assert_replay(&mut game);
}
