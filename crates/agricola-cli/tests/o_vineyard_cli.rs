#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use support::Game;

const VINEYARD: &str = "105021";
const PLAN: [[&str; 2]; 4] = [
    ["p5_reed_stone_wood", "starting_player"],
    ["day_laborer", "sow_and_bake"],
    ["plow_field", "grain_seeds"],
    ["sow_and_bake", "day_laborer"],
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
            let round = game.observation["round"].as_u64()? as usize;
            let desired = PLAN.get(round - 1)?;
            if game.observation["current_player"] == 0 {
                let worker = game.observation["players"][0]["workers"]
                    .as_array()?
                    .iter()
                    .position(Value::is_null)?;
                actions.iter().find(|action| {
                    action["type"] == "place"
                        && action["worker"] == worker
                        && action["space"] == desired[worker]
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
                "Vineyard route stopped in round {} for player {}: pending={}, lifecycle={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["lifecycle"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Vineyard continuation exceeded its bound");
}

fn turn(game: &mut Game, round: u8, used: usize) {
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
                == used
    });
}

fn settle(game: &mut Game) {
    drive_until(game, |view| {
        view["phase"] == "work" && view["pending"].is_null() && view["lifecycle"].is_null()
    });
}

fn food(view: &Value) -> u64 {
    view["players"][0]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0)
}

fn stacks(view: &Value) -> &serde_json::Map<String, Value> {
    view["players"][0]["card_crops"]["stacks"][VINEYARD]
        .as_object()
        .unwrap()
}

fn events<'a>(view: &'a Value, kind: &str) -> Vec<&'a Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == kind
                && event["result"]["source_player"] == 0
                && event["result"]["source"]["kind"] == "card"
                && event["result"]["source"]["card"] == VINEYARD
        })
        .collect()
}

fn reject(game: &mut Game, id: &str, plan: Value) {
    let before = fs::read(&game.save).unwrap();
    let response = game.request(json!({"id":id,"method":"apply","viewer":0,
        "command":{"type":"choose_farm","player":0,"room_costs":[],"plan":plan}}));
    assert_eq!(response["ok"], false, "{response}");
    assert!(
        fs::read(&game.save).unwrap() == before,
        "invalid sowing changed the save"
    );
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn observe(game: &mut Game, player: usize) -> Value {
    let response =
        game.request(json!({"id":"vineyard-observe","method":"observe","player":player}));
    assert_eq!(response["ok"], true);
    response["result"].clone()
}

fn recovered_core(game: &Game) -> agricola_core::Game {
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let mut core = agricola_core::Game::with_decks(
        saved["seed"].as_u64().unwrap(),
        saved["starting_player"].as_u64().unwrap() as usize,
        serde_json::from_value(saved["decks"].clone()).unwrap(),
    )
    .unwrap();
    for entry in saved["recovery_commands"].as_array().unwrap() {
        assert_eq!(entry["source"], "human");
        core.apply(
            entry["id"].as_str().unwrap(),
            serde_json::from_value(entry["command"].clone()).unwrap(),
        )
        .expect("accepted Vineyard command reconstructs");
    }
    core.validate()
        .expect("reconstructed Vineyard state validates");
    core
}

fn public_replay_core(record: &agricola_core::GameRecord) -> agricola_core::Game {
    let mut core =
        agricola_core::Game::with_decks(record.seed, record.starting_player, record.decks.clone())
            .unwrap();
    let mut next_id = 0;
    for entry in record
        .commands
        .iter()
        .map(Some)
        .chain(std::iter::once(None))
    {
        while core.automatic_advance_available() {
            core.apply_bot(
                &format!("vineyard-public-replay-{next_id}"),
                agricola_core::Command::Advance,
            )
            .expect("public replay automatic stage succeeds");
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry
                .command
                .resolve(&core)
                .expect("public replay decision resolves");
            core.apply_bot(&format!("vineyard-public-replay-{next_id}"), command)
                .expect("public replay decision succeeds");
            next_id += 1;
        }
    }
    core.validate()
        .expect("reconstructed public replay validates");
    core
}

#[track_caller]
fn assert_replay(game: &mut Game) {
    let saved = fs::read(&game.save).unwrap();
    let core = recovered_core(game);
    let record = game.cli(&["record"]);
    let path = game.save.with_file_name("vineyard-public-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed.replay().expect("Vineyard public decisions replay");
    replayed
        .validate()
        .expect("Vineyard public replay validates");
    assert!(
        serde_json::to_value(public_replay_core(&typed)).unwrap()["state"]
            == serde_json::to_value(&core).unwrap()["state"],
        "Vineyard public replay changed raw State"
    );
    assert!(
        serde_json::to_value(replayed.record()).unwrap() == record,
        "Vineyard public replay changed the complete record"
    );
    for player in 0..5 {
        let live = without_undo_ui(observe(game, player));
        let replay = game.cli_for(player, &["replay"]);
        assert!(
            without_undo_ui(replay["observation"].clone()) == live,
            "Vineyard CLI replay changed viewer {player}"
        );
        assert!(
            replay["record"] == record,
            "Vineyard CLI replay changed the complete record"
        );
        assert!(
            without_undo_ui(serde_json::to_value(replayed.observe(player).unwrap()).unwrap())
                == live,
            "Vineyard Core replay changed viewer {player}"
        );
        assert!(
            game.cli_for(player, &["replay", "--record", path.to_str().unwrap()]) == replay,
            "Vineyard external record changed replay"
        );
    }
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "Vineyard read-only replay changed the save"
    );
}

fn sow(game: &mut Game, plan: &Value, id: &str) {
    let plan = plan.to_string();
    let command = ["farm", "--player", "0", "--plan", &plan, "--id", id];
    game.cli_apply_for(0, &command);
    let once = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &command);
    assert!(
        fs::read(&game.save).unwrap() == once,
        "sowing retry changed the save"
    );
    game.restart();
    settle(game);
}

struct SownVineyard {
    game: Game,
    activation: Value,
    planted: serde_json::Map<String, Value>,
    checkpoint_state: Value,
    checkpoint_views: Vec<Value>,
    before_record: Value,
}

fn sown_vineyard() -> SownVineyard {
    let mut game = Game::new_with_decks(85, "e,o");
    assert_eq!(game.observation["decks"], json!(["e", "o"]));
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(VINEYARD))
    );
    turn(&mut game, 1, 0);
    game.place("p5_reed_stone_wood");
    turn(&mut game, 1, 1);
    game.place("starting_player");
    game.choose_card(VINEYARD);
    settle(&mut game);
    assert!(game.owned(VINEYARD));
    let activation = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == VINEYARD)
        .unwrap();
    assert_eq!(activation["card"]["payment"], json!({"wood":1,"stone":1}));
    let activation = activation["operation"]["event_id"].clone();

    turn(&mut game, 2, 0);
    game.place("day_laborer");
    turn(&mut game, 2, 1);
    let checkpoint = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let checkpoint_state = serde_json::to_value(recovered_core(&game)).unwrap()["state"].clone();
    let checkpoint_views = (0..5).map(|player| observe(&mut game, player)).collect();
    let before_food = food(&checkpoint);
    assert!(before_food >= 3);
    game.place("sow_and_bake");
    for (id, plantings) in [
        (
            "fourth-slot",
            json!([{"site":{"kind":"card","card":VINEYARD,"slot":3},"crop":"food"}]),
        ),
        (
            "duplicate-slot",
            json!([
            {"site":{"kind":"card","card":VINEYARD,"slot":0},"crop":"food"},
            {"site":{"kind":"card","card":VINEYARD,"slot":0},"crop":"food"}]),
        ),
        (
            "wrong-crop",
            json!([{"site":{"kind":"card","card":VINEYARD,"slot":0},"crop":"grain"}]),
        ),
        (
            "wrong-card",
            json!([{"site":{"kind":"card","card":"101018","slot":0},"crop":"food"}]),
        ),
    ] {
        reject(&mut game, id, json!({"type":"sow","plantings":plantings}));
    }
    let plan = json!({"type":"sow","plantings":(0..3).map(|slot| json!({
        "site":{"kind":"card","card":VINEYARD,"slot":slot},"crop":"food"})).collect::<Vec<_>>()});
    sow(&mut game, &plan, "vineyard-three-slots");
    assert_eq!(food(&game.observation), before_food - 3);
    let planted = stacks(&game.observation).clone();
    assert_eq!(planted.len(), 3);
    assert_eq!(
        planted
            .values()
            .map(|stack| stack["id"].as_u64().unwrap())
            .collect::<BTreeSet<_>>()
            .len(),
        3
    );
    for stack in planted.values() {
        assert_eq!(stack["crop"], "food");
        assert_eq!(stack["count"], 3);
        assert_eq!(
            stack["source"],
            json!({"kind":"physical","source":{"card":VINEYARD,"owner":0,"activation_event_id":activation}})
        );
    }
    assert!(events(&game.observation, "field_receipt").is_empty());
    assert!(
        game.observation["players"][0]["farm"]["cells"]
            .as_array()
            .unwrap()
            .iter()
            .all(|cell| cell["kind"] != "field")
    );
    let body = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "farm_body" && event["farm"]["plan"] == plan)
        .unwrap();
    assert_eq!(body["farm"]["cost"], json!({"food":3}));
    assert_eq!(
        body["farm"]["sow_sources"],
        json!(vec![
            json!({"source":{"kind":"physical","source":{"card":VINEYARD,"owner":0,"activation_event_id":activation}}});
            3
        ])
    );
    assert_replay(&mut game);
    SownVineyard {
        game,
        activation,
        planted,
        checkpoint_state,
        checkpoint_views,
        before_record,
    }
}

#[test]
fn normal_e_o_vineyard_sows_exact_stacks_and_undoes_after_save_retry_and_public_replay() {
    let SownVineyard {
        mut game,
        checkpoint_state,
        checkpoint_views,
        before_record,
        ..
    } = sown_vineyard();
    let undo = ["undo", "--player", "0", "--id", "undo-vineyard-sow"];
    game.cli_apply_for(0, &undo);
    let undone = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, &undo);
    assert!(
        fs::read(&game.save).unwrap() == undone,
        "Vineyard Undo retry changed the save"
    );
    assert!(
        serde_json::to_value(recovered_core(&game)).unwrap()["state"] == checkpoint_state,
        "Vineyard Undo changed raw State"
    );
    for (player, before) in checkpoint_views.into_iter().enumerate() {
        assert!(
            without_undo_ui(observe(&mut game, player)) == without_undo_ui(before),
            "Vineyard Undo changed viewer {player}"
        );
    }
    assert!(
        game.cli(&["record"]) == before_record,
        "Vineyard Undo changed the complete record"
    );
}

#[test]
fn normal_e_o_vineyard_harvests_exact_card_stacks_after_save_retry_and_public_replay() {
    let SownVineyard {
        mut game,
        activation,
        planted,
        ..
    } = sown_vineyard();
    turn(&mut game, 3, 0);
    game.place("plow_field");
    let plow = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_farm" && action["plan"]["type"] == "plow")
        .unwrap()
        .clone();
    game.apply(plow);
    turn(&mut game, 3, 1);
    game.place("grain_seeds");
    turn(&mut game, 4, 0);
    let cell = game.observation["players"][0]["farm"]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .position(|cell| cell["kind"] == "field" && cell["stacks"] == json!([]))
        .expect("a real empty physical field");
    game.place("sow_and_bake");
    reject(
        &mut game,
        "food-cannot-grow-on-a-physical-field",
        json!({"type":"sow","plantings":[
        {"site":{"kind":"farm_cell","cell":cell},"crop":"food"}]}),
    );
    reject(
        &mut game,
        "occupied-vineyard-slot",
        json!({"type":"sow","plantings":[
        {"site":{"kind":"card","card":VINEYARD,"slot":0},"crop":"food"}]}),
    );
    let grain = json!({"type":"sow","plantings":[{"site":{"kind":"farm_cell","cell":cell},"crop":"grain"}]});
    sow(&mut game, &grain, "vineyard-physical-grain");
    turn(&mut game, 4, 1);
    game.place("day_laborer");
    settle(&mut game);
    let before_harvest = food(&game.observation);
    drive_until(&mut game, |view| !events(view, "crop_harvest").is_empty());
    assert_eq!(food(&game.observation), before_harvest);
    game.restart();
    drive_until(&mut game, |view| events(view, "field_receipt").len() == 1);
    assert_eq!(food(&game.observation), before_harvest + 1);
    game.restart();
    drive_until(&mut game, |view| events(view, "field_receipt").len() == 3);
    assert_eq!(food(&game.observation), before_harvest + 3);
    assert!(
        stacks(&game.observation)
            .values()
            .all(|stack| stack["crop"] == "food" && stack["count"] == 2)
    );
    let harvests = events(&game.observation, "crop_harvest");
    let receipts = events(&game.observation, "field_receipt");
    assert_eq!(harvests.len(), 3);
    for stack in planted.values() {
        let harvest = harvests
            .iter()
            .find(|event| event["result"]["source"]["stack"] == stack["id"])
            .unwrap();
        let receipt = receipts
            .iter()
            .find(|event| event["result"]["source"]["stack"] == stack["id"])
            .unwrap();
        assert_eq!(
            receipt["result"]["source"]["activation_event_id"],
            activation
        );
        assert_eq!(receipt["result"]["goods"], json!({"food":1}));
        assert_eq!(
            receipt["result"]["from"],
            json!({"kind":"crop_field","player":0,"source":receipt["result"]["source"]})
        );
        assert_eq!(
            receipt["operation"]["parent_event_id"],
            harvest["operation"]["event_id"]
        );
        assert_eq!(
            receipt["result"]["cause_event_id"],
            harvest["operation"]["event_id"]
        );
    }
    drive_until(&mut game, |view| {
        view["phase"] == "feeding" && view["feeding"]["player"] == 0
    });
    assert_eq!(food(&game.observation), before_harvest + 3);
    assert_eq!(events(&game.observation, "field_receipt").len(), 3);
    game.restart();
    assert_replay(&mut game);
}
