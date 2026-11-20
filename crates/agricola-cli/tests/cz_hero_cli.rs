#[allow(dead_code)]
mod support;

use agricola_core::cards::{CardId, Deck};
use agricola_core::farm::Farm;
use serde_json::{Value, json};
use std::fs;
use std::time::Instant;
use support::Game;

const HERO: &str = "107005";
const OWNER: usize = 0;
const VISITOR: usize = 1;
const OCCUPATION: &str = "p5_occupation_or_family_growth";
const BOAR: &str = "wild_boar";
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
            let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            setup.hands[OWNER].contains(&CardId::try_from(107005).unwrap())
                && setup.round_order[7] == BOAR
        })
        .expect("a bounded normal E/Cz deal gives Hero and reveals boars in round eight")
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
    serde_json::from_value(view["players"][OWNER]["farm"].clone()).unwrap()
}

fn summary(view: &Value) -> Value {
    json!({
        "round":view["round"], "phase":view["phase"],
        "current":view["current_player"], "decision":view["decision_player"],
        "stage":view["pending"]["next_stage"],
        "lifecycle":{"target":view["lifecycle"]["operation"]["target"],
            "boundary":view["lifecycle"]["boundary"],
            "subject":view["lifecycle"]["subject"]["type"]},
        "actions":view["legal_actions"].as_array().unwrap().iter()
            .map(|action| action["type"].clone()).collect::<Vec<_>>()
    })
}

fn differing_paths(left: &Value, right: &Value) -> Vec<String> {
    fn walk(left: &Value, right: &Value, path: String, paths: &mut Vec<String>) {
        if left == right || paths.len() >= 8 {
            return;
        }
        match (left, right) {
            (Value::Object(left), Value::Object(right)) => {
                for key in left
                    .keys()
                    .chain(right.keys().filter(|key| !left.contains_key(*key)))
                {
                    match (left.get(key), right.get(key)) {
                        (Some(left), Some(right)) => {
                            walk(left, right, format!("{path}/{key}"), paths)
                        }
                        _ => paths.push(format!("{path}/{key}")),
                    }
                    if paths.len() >= 8 {
                        break;
                    }
                }
            }
            (Value::Array(left), Value::Array(right)) => {
                if left.len() != right.len() {
                    paths.push(format!("{path}/length"));
                }
                for (index, (left, right)) in left.iter().zip(right).enumerate() {
                    walk(left, right, format!("{path}/{index}"), paths);
                }
            }
            _ => paths.push(path),
        }
    }
    let mut paths = Vec::new();
    walk(left, right, String::new(), &mut paths);
    paths
}

fn equal(left: &Value, right: &Value, label: &str) {
    assert!(left == right, "{label}: {:?}", differing_paths(left, right));
}

fn observe(game: &mut Game, viewer: usize) -> Value {
    let response = game.request(json!({"id":"hero-observe","method":"observe","player":viewer}));
    assert_eq!(response["ok"], true);
    response["result"].clone()
}

fn reserved(round: u64, space: &str) -> bool {
    match round {
        1 => ["p5_wood_4", "p5_reed_stone_wood"].contains(&space),
        2 => ["p5_reed_stone_wood", "build_rooms_or_stables"].contains(&space),
        3 => [OCCUPATION, "day_laborer"].contains(&space),
        8 | 9 => space == BOAR,
        _ => false,
    }
}

fn next_command(view: &Value) -> Option<Value> {
    let actions = view["legal_actions"].as_array()?;
    ["advance", "finish_timing", "choose_traveling_players", "finish_action"]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .cloned()
        .or_else(|| {
            actions.iter().find(|action| {
                action["type"] == "choose_family_growth_destination"
                    && action["destination"] == "supply"
            }).cloned()
        })
        .or_else(|| {
            actions.iter().find(|action| action["type"] == "feed" && action["food"] == 0).cloned()
        })
        .or_else(|| {
            let housing = &view["housing"];
            (!housing.is_null()).then(|| {
                json!({"type":"choose_housing","player":housing["player"],"plan":housing["recommended"]})
            })
        })
        .or_else(|| {
            let round = view["round"].as_u64()?;
            let player = view["current_player"].as_u64()? as usize;
            let worker = view["worker_availability"][player].as_array()?.iter()
                .position(|worker| worker["kind"] == "available")?;
            let planned = match (round, player, worker) {
                (1, OWNER, 0) => Some("p5_wood_4"),
                (1, OWNER, 1) | (2, OWNER, 0) => Some("p5_reed_stone_wood"),
                (2, OWNER, 1) => Some("build_rooms_or_stables"),
                (3, OWNER, 0) => Some(OCCUPATION),
                (3, OWNER, 1) => Some("day_laborer"),
                (9, OWNER, 0) => Some(BOAR),
                _ => None,
            };
            actions.iter().find(|action| {
                action["type"] == "place"
                    && action["worker"] == worker
                    && action["space"].as_str().is_some_and(|space| {
                        planned.map_or_else(
                            || FILLER.contains(&space) && !reserved(round, space),
                            |planned| space == planned,
                        )
                    })
            }).cloned()
        })
}

fn drive_until(game: &mut Game, goal: &str, stop: impl Fn(&Value) -> bool) {
    let started = Instant::now();
    let mut recent = Vec::new();
    for _ in 0..4000 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        recent.push(summary(&game.observation));
        if recent.len() > 5 {
            recent.remove(0);
        }
        assert!(
            started.elapsed().as_secs() < 300,
            "Hero route timed out before {goal}: {}",
            json!(recent)
        );
        let command = next_command(&game.observation)
            .unwrap_or_else(|| panic!("Hero route stopped before {goal}: {}", json!(recent)));
        game.apply(command);
    }
    panic!(
        "Hero exceeded its bounded route to {goal}: {}",
        json!(recent)
    );
}

fn turn(game: &mut Game, round: u8, worker: usize) {
    drive_until(game, "planned ordinary owner turn", |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == OWNER
            && stable(view)
            && view["players"][OWNER]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|location| !location.is_null())
                .count()
                == worker
    });
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn retry(game: &mut Game, viewer: usize, args: &[&str]) -> Value {
    let first = game.cli_for(viewer, args);
    let saved = fs::read(&game.save).unwrap();
    let id = args.windows(2).find(|pair| pair[0] == "--id").unwrap()[1];
    let durable: Value = serde_json::from_slice(&saved).unwrap();
    let entries: Vec<_> = durable["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["id"] == id)
        .collect();
    assert_eq!(entries.len(), 1, "{id} was not saved exactly once");
    let command = entries[0]["command"].clone();
    let request = json!({"id":id,"method":"apply","viewer":viewer,"command":command});
    let repeated = game.request(request.clone());
    assert_eq!(repeated["ok"], true);
    equal(
        &repeated["result"],
        &first,
        "serve resend changed its response",
    );
    game.apply_id(id, command);
    game.restart();
    let restarted = game.request(request);
    assert_eq!(restarted["ok"], true);
    equal(
        &restarted["result"],
        &first,
        "restart resend changed its response",
    );
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "resend changed the save"
    );
    first
}

fn reject(game: &mut Game, viewer: usize, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before: Vec<_> = (0..5).map(|player| observe(game, player)).collect();
    let response =
        game.request(json!({"id":id,"method":"apply","viewer":viewer,"command":command}));
    assert_eq!(response["ok"], false, "{id} was accepted");
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "{id} changed the save"
    );
    for (player, before) in before.iter().enumerate() {
        equal(
            &observe(game, player),
            before,
            &format!("{id} changed viewer {player}"),
        );
    }
}

fn recovered_core(game: &Game) -> agricola_core::Game {
    let durable: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let mut core = agricola_core::Game::with_decks(
        durable["seed"].as_u64().unwrap(),
        durable["starting_player"].as_u64().unwrap() as usize,
        serde_json::from_value(durable["decks"].clone()).unwrap(),
    )
    .unwrap();
    for entry in durable["recovery_commands"].as_array().unwrap() {
        assert_eq!(entry["source"], "human");
        core.apply(
            entry["id"].as_str().unwrap(),
            serde_json::from_value(entry["command"].clone()).unwrap(),
        )
        .expect("actual accepted recovery command reconstructs");
    }
    core.validate().expect("reconstructed Hero state validates");
    core
}

fn checkpoint(game: &mut Game) -> agricola_core::Game {
    let core = recovered_core(game);
    let snapshot = serde_json::to_value(&core).unwrap();
    let restored: agricola_core::Game = serde_json::from_value(snapshot.clone()).unwrap();
    restored
        .validate()
        .expect("Hero checkpoint roundtrip validates");
    equal(
        &serde_json::to_value(&restored).unwrap(),
        &snapshot,
        "checkpoint changed full Core state",
    );
    for viewer in 0..5 {
        equal(
            &serde_json::to_value(core.observe(viewer).unwrap()).unwrap(),
            &observe(game, viewer),
            "recovery changed a complete viewer observation",
        );
    }
    game.restart();
    core
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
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
                &format!("hero-public-replay-{next_id}"),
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
            core.apply_bot(&format!("hero-public-replay-{next_id}"), command)
                .expect("public replay decision succeeds");
            next_id += 1;
        }
    }
    core.validate()
        .expect("reconstructed public replay validates");
    core
}

fn assert_replay(game: &mut Game) -> Value {
    let saved = fs::read(&game.save).unwrap();
    let record = game.cli_for(OWNER, &["record"]);
    let path = game.save.with_file_name("hero-public-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed
        .replay()
        .expect("normal Hero decisions publicly replay");
    replayed.validate().expect("public Hero replay validates");
    assert!(
        serde_json::to_value(public_replay_core(&typed)).unwrap()["state"]
            == serde_json::to_value(recovered_core(game)).unwrap()["state"],
        "Hero public replay changed raw State"
    );
    equal(
        &serde_json::to_value(replayed.record()).unwrap(),
        &record,
        "Core replay changed the complete record",
    );
    for viewer in 0..5 {
        let live = observe(game, viewer);
        let replay = game.cli_for(viewer, &["replay"]);
        equal(
            &without_undo_ui(replay["observation"].clone()),
            &without_undo_ui(live.clone()),
            "CLI public replay changed a complete observation",
        );
        equal(
            &replay["record"],
            &record,
            "CLI replay changed the complete record",
        );
        equal(
            &game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]),
            &replay,
            "external public record changed replay",
        );
        equal(
            &without_undo_ui(serde_json::to_value(replayed.observe(viewer).unwrap()).unwrap()),
            &without_undo_ui(live),
            "Core public replay changed a complete observation",
        );
    }
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "read-only replay changed the save"
    );
    record
}

fn hero_choice(view: &Value, activation: &Value) -> Option<Value> {
    view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_effect"
                && action["player"] == OWNER
                && action["key"]["kind"] == "ability"
                && action["key"]["instance_id"] == *activation
        })
        .cloned()
}

fn births(view: &Value) -> Vec<&Value> {
    view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "family_grow_body")
        .collect()
}

fn assert_next_round_from_actual_recovery(game: &Game, activation: &Value) {
    let mut core = recovered_core(game);
    let mut fed_newborn = false;
    for index in 0..1200 {
        let initial = serde_json::to_value(core.observe(OWNER).unwrap()).unwrap();
        let viewer = initial["decision_player"].as_u64().unwrap_or(OWNER as u64) as usize;
        let view = serde_json::to_value(core.observe(viewer).unwrap()).unwrap();
        if view["round"] == 10 && view["phase"] == "work" && stable(&view) {
            assert!(fed_newborn, "round-nine feeding omitted the actual newborn");
            assert_eq!(view["players"][OWNER]["newborns"], json!([]));
            assert_eq!(view["worker_availability"][OWNER][2]["kind"], "available");
            assert_eq!(view["players"][OWNER]["workers"][2], Value::Null);
            assert!(
                hero_choice(
                    &serde_json::to_value(core.observe(OWNER).unwrap()).unwrap(),
                    activation
                )
                .is_none()
            );
            core.validate().unwrap();
            return;
        }
        if view["feeding"]["player"] == OWNER {
            assert_eq!(view["feeding"]["required"], 5);
            fed_newborn = true;
        }
        let command = next_command(&view)
            .unwrap_or_else(|| panic!("Hero newborn continuation stopped: {}", summary(&view)));
        core.apply(
            &format!("hero-next-round-{index}"),
            serde_json::from_value(command).unwrap(),
        )
        .unwrap();
    }
    panic!("Hero newborn did not reach its bounded next-round eligibility check");
}

#[test]
fn hero_normal_e_cz_paid_occupation_real_boar_workerless_birth_retry_replay_and_last_undo() {
    let mut game = Game::new_with_decks(normal_seed(), "e,cz");
    let opening = observe(&mut game, OWNER);
    assert!(
        opening["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(HERO))
    );
    let private: Vec<_> = opening["cards"]["hand"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card.as_str() != Some(HERO))
        .cloned()
        .collect();
    let foreign_hand = observe(&mut game, VISITOR)["cards"]["hand"].clone();

    turn(&mut game, 2, 1);
    let resources = observe(&mut game, OWNER);
    assert_eq!(stock(&resources, OWNER, "wood"), 6);
    assert_eq!(stock(&resources, OWNER, "reed"), 2);
    retry(
        &mut game,
        OWNER,
        &[
            "place",
            "--player",
            "0",
            "--worker",
            "1",
            "--space",
            "build_rooms_or_stables",
            "--id",
            "hero-place-room",
        ],
    );
    at_stage(&mut game, "action_choice");
    let room = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_farm"
                && action["plan"] == json!({"type":"build","rooms":[2],"stables":[]})
                && action["room_costs"] == json!([{"kind":"ordinary"}])
        })
        .expect("actual collected resources offer one ordinary room")
        .clone();
    retry(
        &mut game,
        OWNER,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &room["plan"].to_string(),
            "--room-costs",
            &room["room_costs"].to_string(),
            "--id",
            "hero-real-room",
        ],
    );
    at_stage(&mut game, "payment_body");
    retry(&mut game, OWNER, &["advance", "--id", "hero-room-payment"]);
    assert_eq!(stock(&game.observation, OWNER, "wood"), 1);
    assert_eq!(stock(&game.observation, OWNER, "reed"), 0);
    at_stage(&mut game, "farm_body");
    assert_eq!(farm(&game.observation).room_count(), 2);
    retry(&mut game, OWNER, &["advance", "--id", "hero-room-body"]);
    assert_eq!(farm(&game.observation).room_count(), 3);

    turn(&mut game, 3, 0);
    let before_play = observe(&mut game, OWNER);
    retry(
        &mut game,
        OWNER,
        &[
            "place",
            "--player",
            "0",
            "--worker",
            "0",
            "--space",
            OCCUPATION,
            "--id",
            "hero-place-occupation",
        ],
    );
    at_stage(&mut game, "action_choice");
    retry(
        &mut game,
        OWNER,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            HERO,
            "--id",
            "hero-choose-card",
        ],
    );
    at_stage(&mut game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    assert_eq!(
        stock(&game.observation, OWNER, "food"),
        stock(&before_play, OWNER, "food")
    );
    retry(
        &mut game,
        OWNER,
        &["advance", "--id", "hero-ordinary-occupation-fee"],
    );
    assert_eq!(
        stock(&game.observation, OWNER, "food"),
        stock(&before_play, OWNER, "food") - 1
    );
    at_stage(&mut game, "card_body");
    retry(&mut game, OWNER, &["advance", "--id", "hero-card-body"]);
    let played = observe(&mut game, OWNER);
    let play = played["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == HERO)
        .unwrap();
    let activation = play["operation"]["event_id"].clone();
    let occupation_cause = play["action_cause"].clone();
    assert_eq!(play["card"]["payment"], json!({"food":1}));
    drive_until(&mut game, "printed on-play Food receipt Before", |view| {
        view["lifecycle"]["subject"]["type"] == "immediate_card_receipt"
            && view["lifecycle"]["subject"]["card"] == HERO
            && view["lifecycle"]["boundary"] == "before"
    });
    let receipt_before = observe(&mut game, OWNER);
    let receipt_subject = receipt_before["lifecycle"]["subject"].clone();
    assert_eq!(receipt_subject["goods"], json!({"food":3}));
    assert_eq!(receipt_subject["from"], json!({"kind":"general_stock"}));
    assert_eq!(receipt_subject["activation_event_id"], activation);
    assert_eq!(
        receipt_before["lifecycle"]["operation"]["parent_event_id"],
        activation
    );
    retry(&mut game, OWNER, &["advance", "--id", "hero-food-before"]);
    let receipt_body = observe(&mut game, OWNER);
    equal(
        &receipt_body["lifecycle"]["subject"],
        &receipt_subject,
        "Food receipt Body changed source",
    );
    assert!(receipt_body["lifecycle"]["boundary"].is_null());
    assert_eq!(
        stock(&receipt_body, OWNER, "food"),
        stock(&receipt_before, OWNER, "food")
    );
    retry(&mut game, OWNER, &["advance", "--id", "hero-food-body"]);
    let received = observe(&mut game, OWNER);
    assert_eq!(received["lifecycle"]["boundary"], "after");
    equal(
        &received["lifecycle"]["subject"],
        &receipt_subject,
        "Food receipt After changed source",
    );
    assert_eq!(
        stock(&received, OWNER, "food"),
        stock(&receipt_before, OWNER, "food") + 3
    );
    let food_receipts: Vec<_> = received["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "immediate_card_receipt"
                && event["result"]["card"] == HERO
        })
        .collect();
    assert_eq!(food_receipts.len(), 1);
    assert_eq!(food_receipts[0]["actor"], OWNER);
    assert_eq!(food_receipts[0]["action_cause"], occupation_cause);
    assert_eq!(food_receipts[0]["result"], receipt_subject);
    for player in 1..5 {
        equal(
            &received["players"][player],
            &receipt_before["players"][player],
            "Hero Food went to another player",
        );
    }
    drive_until(&mut game, "paid Hero occupation completed", stable);
    assert!(
        hero_choice(&game.observation, &activation).is_none(),
        "a real boar is required"
    );

    turn(&mut game, 9, 0);
    let before_boar = observe(&mut game, OWNER);
    let record_before_boar = game.cli_for(OWNER, &["record"]);
    assert_eq!(farm(&before_boar).room_count(), 3);
    assert_eq!(
        before_boar["players"][OWNER]["workers"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(stock(&before_boar, OWNER, "boar"), 0);
    let board = before_boar["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == BOAR)
        .unwrap();
    assert_eq!(board["accumulation"]["boar"], 2);
    retry(
        &mut game,
        OWNER,
        &[
            "place",
            "--player",
            "0",
            "--worker",
            "0",
            "--space",
            BOAR,
            "--id",
            "hero-real-boar-placement",
        ],
    );
    drive_until(
        &mut game,
        "real board boar receipt awaiting housing",
        |view| !view["housing"].is_null() && hero_choice(view, &activation).is_some(),
    );
    let interrupted = observe(&mut game, OWNER);
    assert_eq!(interrupted["housing"]["player"], OWNER);
    assert_eq!(interrupted["pending"]["space"], BOAR);
    assert_eq!(stock(&interrupted, OWNER, "boar"), 2);
    let emptied = interrupted["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == BOAR)
        .unwrap();
    assert_eq!(
        emptied["accumulation"]
            .as_object()
            .unwrap()
            .get("boar")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        0
    );
    assert!(
        interrupted["players"][OWNER]["housing"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let real_receipts: Vec<_> = interrupted["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "goods_receive_body"
                && event["space"] == BOAR
                && event["actor"] == OWNER
        })
        .collect();
    assert_eq!(real_receipts.len(), 1);
    assert_eq!(real_receipts[0]["goods"][0]["goods"]["boar"], 2);
    assert_eq!(
        real_receipts[0]["goods"][0]["from"],
        json!({"kind":"action_space","space":BOAR})
    );
    let choice = hero_choice(&interrupted, &activation).unwrap();
    assert_eq!(choice["key"]["ability_index"], 0);
    let foreign = observe(&mut game, VISITOR);
    assert!(hero_choice(&foreign, &activation).is_none());
    equal(
        &foreign["cards"]["hand"],
        &foreign_hand,
        "foreign hand changed",
    );
    for card in private {
        assert!(
            !foreign.to_string().contains(card.as_str().unwrap()),
            "foreign view exposed a private owner card"
        );
    }
    let mut wrong_actor = choice.clone();
    wrong_actor["player"] = json!(VISITOR);
    reject(&mut game, VISITOR, "hero-wrong-actor", wrong_actor);
    let mut forged_source = choice.clone();
    forged_source["key"]["instance_id"] = json!(activation.as_u64().unwrap() + 1);
    reject(&mut game, OWNER, "hero-forged-activation", forged_source);
    let mut extra = choice.clone();
    extra["payment"] = json!({"boar":0});
    reject(&mut game, OWNER, "hero-forged-payment", extra);
    retry(
        &mut game,
        OWNER,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &choice["key"].to_string(),
            "--id",
            "hero-use-once",
        ],
    );
    drive_until(&mut game, "Hero boar payment Before", |view| {
        view["lifecycle"]["subject"]["type"] == "ability_payment"
            && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == HERO
            && view["lifecycle"]["boundary"] == "before"
    });
    let payment_before = observe(&mut game, OWNER);
    let subject = payment_before["lifecycle"]["subject"].clone();
    assert_eq!(subject["goods"], json!({"boar":1}));
    assert_eq!(subject["source"]["key"], choice["key"]);
    assert_eq!(
        subject["source"]["source"],
        json!({"kind":"physical","source":{"card":HERO,"owner":OWNER,"activation_event_id":activation}})
    );
    assert_eq!(payment_before["lifecycle"]["actor"], OWNER);
    assert_eq!(
        payment_before["lifecycle"]["operation"]["target"],
        "goods-pay"
    );
    assert_eq!(
        payment_before["lifecycle"]["operation"]["parent_event_id"],
        subject["source"]["trigger_event_id"]
    );
    equal(
        &payment_before["players"],
        &interrupted["players"],
        "Hero choice paid or grew early",
    );
    equal(
        &payment_before["spaces"],
        &interrupted["spaces"],
        "Hero choice placed a worker",
    );
    retry(
        &mut game,
        OWNER,
        &["advance", "--id", "hero-boar-payment-before"],
    );
    let payment_body = observe(&mut game, OWNER);
    assert!(payment_body["lifecycle"]["boundary"].is_null());
    equal(
        &payment_body["lifecycle"]["subject"],
        &subject,
        "Boar payment Body changed source",
    );
    assert_eq!(stock(&payment_body, OWNER, "boar"), 2);
    reject(
        &mut game,
        OWNER,
        "hero-forged-payment-body",
        json!({"type":"advance","source":subject["source"],"goods":{"boar":0}}),
    );
    retry(
        &mut game,
        OWNER,
        &["advance", "--id", "hero-boar-payment-body"],
    );
    let paid = observe(&mut game, OWNER);
    assert_eq!(paid["lifecycle"]["boundary"], "after");
    equal(
        &paid["lifecycle"]["subject"],
        &subject,
        "Boar payment After changed source",
    );
    assert_eq!(stock(&paid, OWNER, "boar"), 1);
    assert_eq!(
        stock(&paid, OWNER, "food"),
        stock(&interrupted, OWNER, "food")
    );
    assert_eq!(
        paid["players"][OWNER]["workers"].as_array().unwrap().len(),
        2
    );
    equal(
        &paid["trace"],
        &interrupted["trace"],
        "Boar payment fabricated a placement or birth",
    );
    let payment_id = paid["lifecycle"]["operation"]["event_id"].clone();
    let payment = paid["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["operation"]["event_id"] == payment_id && event["boundary"].is_null())
        .unwrap();
    assert!(
        payment["action_cause"].is_null(),
        "Game.During payment borrowed the boar placement cause"
    );
    assert_eq!(
        payment["result"],
        json!({"type":"payment","goods":{"boar":1}})
    );
    checkpoint(&mut game);

    at_stage(&mut game, "family_grow_before");
    let growth_before = observe(&mut game, OWNER);
    assert!(births(&growth_before).is_empty());
    retry(&mut game, OWNER, &["advance", "--id", "hero-growth-before"]);
    let growth_body = observe(&mut game, OWNER);
    assert_eq!(growth_body["pending"]["next_stage"], "family_grow_body");
    equal(
        &growth_body["players"],
        &growth_before["players"],
        "growth Before changed a player",
    );
    checkpoint(&mut game);
    reject(
        &mut game,
        OWNER,
        "hero-forged-growth-body",
        json!({"type":"advance","player":VISITOR,"count":4,"requires_room":false}),
    );
    retry(&mut game, OWNER, &["advance", "--id", "hero-growth-body"]);
    let grown = observe(&mut game, OWNER);
    assert_eq!(grown["pending"]["next_stage"], "family_grow_after");
    assert_eq!(grown["players"][OWNER]["newborns"], json!([2]));
    assert_eq!(
        grown["players"][OWNER]["workers"],
        json!([BOAR, null, null])
    );
    assert_eq!(grown["worker_availability"][OWNER][2]["kind"], "newborn");
    assert_eq!(farm(&grown).room_count(), 3);
    equal(
        &grown["spaces"],
        &interrupted["spaces"],
        "workerless growth occupied an action space",
    );
    for player in 1..5 {
        equal(
            &grown["players"][player],
            &interrupted["players"][player],
            "Hero changed another player",
        );
    }
    let birth = births(&grown);
    assert_eq!(birth.len(), 1);
    assert_eq!(birth[0]["actor"], OWNER);
    assert_eq!(birth[0]["operation"]["target"], "family-growth");
    assert_eq!(
        birth[0]["operation"]["parent_event_id"],
        grown["pending"]["action_event_id"]
    );
    assert!(
        birth[0]["action_cause"].is_null(),
        "workerless growth borrowed a board action cause"
    );
    assert_eq!(
        birth[0]["family"],
        json!({"reed_hut_admission":null,"before_count":2,"after_count":3,
        "newborn_workers":[2],"origin":{"kind":"card_effect","source":HERO},"requires_room":true})
    );
    drive_until(&mut game, "original boar housing resumed", |view| {
        !view["housing"].is_null()
    });
    let resumed = observe(&mut game, OWNER);
    equal(
        &resumed["pending"],
        &interrupted["pending"],
        "Hero lost the original receipt pending",
    );
    equal(
        &resumed["housing"]["cause"],
        &interrupted["housing"]["cause"],
        "Hero changed the housing operation",
    );
    assert_eq!(resumed["housing"]["owned"], json!({"boar":1}));
    assert!(
        resumed["housing"]["recommended"]["released"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    assert!(hero_choice(&resumed, &activation).is_none());
    reject(&mut game, OWNER, "hero-second-use", choice);
    let core = checkpoint(&mut game);
    let snapshot = serde_json::to_value(core).unwrap();
    let usage: Vec<_> = snapshot["state"]["source_ability_uses"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|usage| {
            usage["use_key"] == json!({"kind":"physical","activation_event_id":activation})
        })
        .collect();
    assert_eq!(usage.len(), 1);
    assert_eq!(usage[0]["count"], 1);
    game.apply(
        json!({"type":"choose_housing","player":OWNER,"plan":resumed["housing"]["recommended"]}),
    );
    drive_until(&mut game, "original boar placement completed", stable);
    let complete = observe(&mut game, OWNER);
    assert_eq!(complete["current_player"], VISITOR);
    assert_eq!(stock(&complete, OWNER, "boar"), 1);
    assert_eq!(
        complete["players"][OWNER]["housing"],
        json!([{"pen":{"type":"house"},"animal":"boar","count":1}])
    );
    assert_eq!(births(&complete).len(), 1);
    let growth_stages: Vec<_> = complete["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"]["event_id"] == birth[0]["operation"]["event_id"])
        .map(|event| event["stage"].clone())
        .collect();
    assert_eq!(
        growth_stages,
        vec![
            json!("family_grow_before"),
            json!("family_grow_body"),
            json!("family_grow_after")
        ]
    );
    let payment_boundaries: Vec<_> = complete["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["operation"]["event_id"] == payment_id)
        .map(|event| event["boundary"].clone())
        .collect();
    assert_eq!(
        payment_boundaries,
        vec![json!("before"), Value::Null, json!("after")]
    );
    assert_next_round_from_actual_recovery(&game, &activation);
    let record = assert_replay(&mut game);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["command"]["type"] == "choose_effect")
            .count(),
        1
    );
    assert_eq!(complete["undo_available_for"], OWNER);
    retry(
        &mut game,
        OWNER,
        &["undo", "--player", "0", "--id", "hero-last-undo"],
    );
    equal(
        &without_undo_ui(observe(&mut game, OWNER)),
        &without_undo_ui(before_boar),
        "last Undo did not restore the complete pre-boar observation",
    );
    equal(
        &game.cli_for(OWNER, &["record"]),
        &record_before_boar,
        "last Undo retained Hero or boar decisions",
    );
}
