#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, Deck};
use agricola_core::{Command, Good};
use serde_json::{Value, json};
use std::fs;
use std::time::Instant;
use support::Game;

const OWNER: usize = 0;
const GOLEM: &str = "107020";
const HEARTH: &str = "101003";
const PLAN: [[&str; 2]; 5] = [
    ["starting_player", "p5_clay_3"],
    ["p5_clay_3", "major_or_minor"],
    ["starting_player", "day_laborer"],
    ["forest", "day_laborer"],
    ["forest", "day_laborer"],
];
const FILLER: &[&str] = &[
    "grain_seeds",
    "p5_wood_4",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
    "plow_field",
    "day_laborer",
    "p5_clay_3",
    "forest",
];

fn normal_seed() -> u64 {
    let golem = cards::card(CardId::Golem).unwrap();
    assert_eq!(CardId::Golem.to_string(), GOLEM);
    assert_eq!(CardId::CookingHearth4.to_string(), HEARTH);
    assert_eq!(cards::metadata(CardId::Golem).deck, Some(Deck::Cz));
    assert_eq!(golem.kind, cards::CardKind::MinorImprovement);
    assert_eq!(golem.printed_points, 1);
    assert_eq!(
        golem.cost,
        cards::CardCost::Resources {
            goods: [(Good::Clay, 2)].into_iter().collect(),
        }
    );
    (0..2048)
        .find(|&seed| {
            let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            setup.hands[OWNER].contains(&CardId::Golem)
                && setup.round_order[..2]
                    .iter()
                    .any(|space| space == "major_or_minor")
        })
        .expect("a bounded ordinary E/Cz deal gives Golem and a round-two improvement action")
}

fn stable(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][OWNER]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn stored(view: &Value) -> usize {
    view["cards"]["stocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|stock| stock["owner"] == OWNER && stock["card"] == GOLEM)
        .flat_map(|stock| stock["goods"].as_array().unwrap())
        .filter(|good| *good == "clay")
        .count()
}

fn space<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == id)
        .unwrap()
}

fn observe(game: &mut Game, viewer: usize) -> Value {
    let response = game.request(json!({"id":"golem-observe","method":"observe","player":viewer}));
    assert_eq!(response["ok"], true);
    response["result"].clone()
}

fn equal(left: &Value, right: &Value, context: &str) {
    assert!(left == right, "{context}");
}

fn next_command(view: &Value) -> Option<Value> {
    let actions = view["legal_actions"].as_array()?;
    ["advance", "finish_timing", "choose_traveling_players", "finish_action"].iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind)).cloned()
        .or_else(|| actions.iter().filter(|action| action["type"] == "feed")
            .max_by_key(|action| action["food"].as_u64()).cloned())
        .or_else(|| {
            let housing = &view["housing"];
            (!housing.is_null()).then(|| json!({"type":"choose_housing","player":housing["player"],"plan":housing["recommended"]}))
        })
        .or_else(|| actions.iter().find(|action| action["type"] == "choose_farm"
            && action["plan"]["type"] == "plow"
            && action["plan"]["cells"].as_array().is_some_and(|cells| cells.len() == 1)).cloned())
        .or_else(|| {
            let round = view["round"].as_u64()? as usize;
            let player = view["current_player"].as_u64()? as usize;
            let worker = view["players"][player]["workers"].as_array()?.iter().position(Value::is_null)?;
            let planned = (player == OWNER).then(|| PLAN[round - 1][worker]);
            let candidates: Vec<_> = planned.map_or_else(
                || FILLER.iter().copied().filter(|space| !PLAN[round - 1].contains(space)).collect(),
                |space| vec![space],
            );
            candidates.into_iter().find_map(|space| actions.iter().find(|action|
                action["type"] == "place" && action["worker"] == worker && action["space"] == space)).cloned()
        })
}

fn drive_until(game: &mut Game, goal: &str, stop: impl Fn(&Value) -> bool) {
    let started = Instant::now();
    for _ in 0..1600 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(
            started.elapsed().as_secs() < 300,
            "Golem route timed out before {goal}"
        );
        assert!(game.observation["round"].as_u64().unwrap() <= 5);
        let command = next_command(&game.observation).unwrap_or_else(|| panic!(
            "Golem route stopped before {goal}: {}", json!({
                "round":game.observation["round"], "phase":game.observation["phase"],
                "current":game.observation["current_player"], "pending":game.observation["pending"],
                "lifecycle":game.observation["lifecycle"], "timing":game.observation["timing"],
                "legal_actions":game.observation["legal_actions"],
            })
        ));
        game.apply(command);
    }
    panic!("Golem route exceeded its command bound before {goal}");
}

fn turn(game: &mut Game, round: u8, used: usize) {
    drive_until(game, "planned owner turn", |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == OWNER
            && stable(view)
            && view["players"][OWNER]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|worker| !worker.is_null())
                .count()
                == used
    });
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn retry(game: &mut Game, args: &[&str]) -> Value {
    let first = game.cli_for(OWNER, args);
    let saved = fs::read(&game.save).unwrap();
    let durable: Value = serde_json::from_slice(&saved).unwrap();
    let id = args.windows(2).find(|pair| pair[0] == "--id").unwrap()[1];
    let entries: Vec<_> = durable["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["id"] == id)
        .collect();
    assert_eq!(
        entries.len(),
        1,
        "accepted command {id} was not saved exactly once"
    );
    let command = entries[0]["command"].clone();
    let request = json!({"id":id,"method":"apply","viewer":OWNER,"command":command});
    let repeated = game.request(request.clone());
    assert_eq!(repeated["ok"], true);
    equal(
        &repeated["result"],
        &first,
        "serve retry changed the accepted response",
    );
    game.apply_id(id, command);
    game.restart();
    let restarted = game.request(request);
    assert_eq!(restarted["ok"], true);
    equal(
        &restarted["result"],
        &first,
        "restarted retry changed the accepted response",
    );
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    first
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before: Vec<_> = (0..5).map(|viewer| observe(game, viewer)).collect();
    let reply = game.request(json!({"id":id,"method":"apply","viewer":OWNER,"command":command}));
    assert_eq!(reply["ok"], false, "{id} was accepted");
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    for (viewer, before) in before.iter().enumerate() {
        equal(
            &observe(game, viewer),
            before,
            "rejection changed a complete observation",
        );
    }
}

fn recovered_core(game: &Game) -> agricola_core::Game {
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let mut core = agricola_core::Game::with_decks(
        save["seed"].as_u64().unwrap(),
        save["starting_player"].as_u64().unwrap() as usize,
        serde_json::from_value(save["decks"].clone()).unwrap(),
    )
    .unwrap();
    for entry in save["recovery_commands"].as_array().unwrap() {
        assert_eq!(entry["source"], "human");
        core.apply(
            entry["id"].as_str().unwrap(),
            serde_json::from_value(entry["command"].clone()).unwrap(),
        )
        .unwrap();
    }
    core.validate().unwrap();
    core
}

fn checkpoint(game: &mut Game) -> Value {
    let core = recovered_core(game);
    let snapshot = serde_json::to_value(&core).unwrap();
    let restored: agricola_core::Game = serde_json::from_value(snapshot.clone()).unwrap();
    restored.validate().unwrap();
    equal(
        &serde_json::to_value(restored).unwrap(),
        &snapshot,
        "roundtrip changed the complete Core game",
    );
    equal(
        &serde_json::to_value(core.record()).unwrap(),
        &game.cli_for(OWNER, &["record"]),
        "recovery changed the complete public record",
    );
    for viewer in 0..5 {
        equal(
            &serde_json::to_value(core.observe(viewer).unwrap()).unwrap(),
            &observe(game, viewer),
            "recovery changed a complete observation",
        );
    }
    game.restart();
    equal(
        &serde_json::to_value(recovered_core(game)).unwrap(),
        &snapshot,
        "restart changed the complete Core game",
    );
    snapshot
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn assert_replay(game: &mut Game) -> Value {
    let saved = fs::read(&game.save).unwrap();
    let record = game.cli_for(OWNER, &["record"]);
    let wire = serde_json::to_string(&record).unwrap();
    for private_id in [
        "instance_id",
        "activation_event_id",
        "source_activation_event_id",
    ] {
        assert!(
            !wire.contains(private_id),
            "public decisions contain a private activation ID"
        );
    }
    let path = game.save.with_file_name("golem-public-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed.replay().unwrap();
    replayed.validate().unwrap();
    equal(
        &serde_json::to_value(replayed.record()).unwrap(),
        &record,
        "Core replay changed the complete public record",
    );

    // ReplayResult hides its Game, so use public commands to compare every state field.
    let mut core =
        agricola_core::Game::with_decks(typed.seed, typed.starting_player, typed.decks.clone())
            .unwrap();
    let mut next_id = 0;
    for entry in typed.commands.iter().map(Some).chain(std::iter::once(None)) {
        for _ in 0..1600 {
            if !core.automatic_advance_available() {
                break;
            }
            core.apply_bot(&format!("golem-public-replay-{next_id}"), Command::Advance)
                .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("golem-public-replay-{next_id}"), command)
                .unwrap();
            next_id += 1;
        }
    }
    core.validate().unwrap();
    equal(
        &serde_json::to_value(&core).unwrap()["state"],
        &serde_json::to_value(recovered_core(game)).unwrap()["state"],
        "public decisions changed the complete state",
    );
    for viewer in 0..5 {
        let live = without_undo_ui(observe(game, viewer));
        let replay = game.cli_for(viewer, &["replay"]);
        equal(
            &without_undo_ui(replay["observation"].clone()),
            &live,
            "CLI replay changed a complete observation",
        );
        equal(
            &replay["record"],
            &record,
            "CLI replay changed the complete public record",
        );
        equal(
            &game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]),
            &replay,
            "external public record changed replay",
        );
        equal(
            &without_undo_ui(serde_json::to_value(replayed.observe(viewer).unwrap()).unwrap()),
            &live,
            "Core replay changed a complete observation",
        );
    }
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    record
}

fn play(game: &mut Game, card: &str, clay: u64, label: &str) -> Value {
    at_stage(game, "action_choice");
    retry(
        game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            card,
            "--id",
            &format!("{label}-choose"),
        ],
    );
    at_stage(game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"clay":clay})
    );
    let before = stock(&game.observation, "clay");
    retry(game, &["advance", "--id", &format!("{label}-payment")]);
    assert_eq!(stock(&game.observation, "clay"), before - clay);
    at_stage(game, "card_body");
    retry(game, &["advance", "--id", &format!("{label}-body")]);
    let played = observe(game, OWNER);
    let bodies: Vec<_> = played["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == card)
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["card"]["payment"], json!({"clay":clay}));
    json!({"owner":OWNER,"card":card,"round":played["round"],"event_id":bodies[0]["operation"]["event_id"]})
}

fn fuel(game: &mut Game, source: &Value, round: u8, balance: usize) {
    let subject = json!({"type":"stored_good_payment","source":source,"good":"clay","amount":1,
        "from":{"kind":"card_stock","card":GOLEM,"activation_event_id":source["event_id"]},
        "to":{"kind":"general_stock"}});
    drive_until(game, "Golem fuel Before", |view| {
        view["round"] == round
            && view["lifecycle"]["subject"] == subject
            && view["lifecycle"]["boundary"] == "before"
    });
    checkpoint(game);
    let before = observe(game, OWNER);
    assert_eq!(stored(&before), balance);
    assert_eq!(before["lifecycle"]["operation"]["target"], "goods-pay");
    retry(
        game,
        &["advance", "--id", &format!("golem-r{round}-fuel-before")],
    );
    let body = observe(game, OWNER);
    assert!(body["lifecycle"]["boundary"].is_null());
    assert_eq!(body["lifecycle"]["subject"], subject);
    equal(
        &body["players"],
        &before["players"],
        "fuel Before changed player supply",
    );
    assert_eq!(stored(&body), balance);
    checkpoint(game);
    let body_id = format!("golem-r{round}-fuel-body");
    retry(game, &["advance", "--id", &body_id]);
    let after = observe(game, OWNER);
    assert_eq!(after["lifecycle"]["boundary"], "after");
    assert_eq!(after["lifecycle"]["subject"], subject);
    assert_eq!(stored(&after), balance - 1);
    equal(
        &after["players"],
        &before["players"],
        "fuel Body changed player supply",
    );
    equal(
        &after["trace"],
        &before["trace"],
        "fuel created a placement or action",
    );
    reject(
        game,
        &body_id,
        json!({"type":"finish_action","player":OWNER}),
    );
    checkpoint(game);
    retry(
        game,
        &["advance", "--id", &format!("golem-r{round}-fuel-after")],
    );
    checkpoint(game);
}

fn repeat_forest(game: &mut Game, round: u8, source: &Value) {
    turn(game, round, 0);
    let initial = observe(game, OWNER);
    let original = space(&initial, "forest")["accumulation"]["wood"]
        .as_u64()
        .unwrap();
    let wood = stock(&initial, "wood");
    let clay = stock(&initial, "clay");
    let trace_start = initial["trace"].as_array().unwrap().len();
    retry(
        game,
        &[
            "place",
            "--player",
            "0",
            "--worker",
            "0",
            "--space",
            "forest",
            "--id",
            &format!("golem-r{round}-place"),
        ],
    );
    at_stage(game, "goods_receive_body");
    let first = game.observation["pending"].clone();
    assert_eq!(first["golem_repeat"]["source"], *source);
    assert_eq!(first["golem_repeat"]["player"], OWNER);
    assert_eq!(
        first["golem_repeat"]["person"],
        json!({"kind":"family","index":0})
    );
    assert_eq!(first["golem_repeat"]["stage"], "first");
    checkpoint(game);
    retry(
        game,
        &["advance", "--id", &format!("golem-r{round}-first-receive")],
    );
    assert_eq!(stock(&game.observation, "wood"), wood + original);
    at_stage(game, "goods_receipt_reactions");
    checkpoint(game);
    retry(
        game,
        &[
            "advance",
            "--id",
            &format!("golem-r{round}-first-reactions"),
        ],
    );
    drive_until(game, "Golem refill Before", |view| {
        view["lifecycle"]["subject"]["type"] == "golem_refill"
            && view["lifecycle"]["boundary"] == "before"
    });
    let before = observe(game, OWNER);
    let subject = before["lifecycle"]["subject"].clone();
    assert_eq!(subject["space"], "forest");
    assert_eq!(subject["repeat"]["source"], *source);
    assert_eq!(
        subject["repeat"]["first_action_event_id"],
        first["action_event_id"]
    );
    assert_eq!(
        before["lifecycle"]["operation"]["target"],
        "action-space-refill"
    );
    assert_eq!(before["current_player"], OWNER);
    assert!(before["timing"].is_null());
    let first_trace = &before["trace"].as_array().unwrap()[trace_start..];
    assert_eq!(
        first_trace
            .iter()
            .filter(|event| event["stage"] == "action_use_before")
            .count(),
        1
    );
    for stage in [
        "goods_receive_after",
        "goods_take_after",
        "action_use_after",
        "action_use_end",
    ] {
        assert!(first_trace.iter().any(|event| event["stage"] == stage
            && event["action_cause"]["action_event_id"] == first["action_event_id"]));
    }
    assert_eq!(
        space(&before, "forest")["accumulation"]
            .get("wood")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        0
    );
    checkpoint(game);
    retry(
        game,
        &["advance", "--id", &format!("golem-r{round}-refill-before")],
    );
    let body = observe(game, OWNER);
    assert!(body["lifecycle"]["boundary"].is_null());
    assert_eq!(body["lifecycle"]["subject"], subject);
    checkpoint(game);
    let body_id = format!("golem-r{round}-refill-body");
    retry(game, &["advance", "--id", &body_id]);
    let after = observe(game, OWNER);
    assert_eq!(after["lifecycle"]["boundary"], "after");
    assert_eq!(after["lifecycle"]["subject"], subject);
    assert_eq!(space(&after, "forest")["accumulation"], json!({"wood":3}));
    equal(
        &after["players"],
        &before["players"],
        "refill changed player supply",
    );
    reject(
        game,
        &body_id,
        json!({"type":"finish_action","player":OWNER}),
    );
    checkpoint(game);
    retry(
        game,
        &["advance", "--id", &format!("golem-r{round}-refill-after")],
    );
    at_stage(game, "action_use_before");
    let second = game.observation["pending"].clone();
    assert_eq!(second["golem_repeat"]["stage"], "second");
    assert_eq!(
        second["golem_repeat"]["person"],
        first["golem_repeat"]["person"]
    );
    assert_eq!(second["work_turn_event_id"], first["work_turn_event_id"]);
    assert_ne!(second["action_event_id"], first["action_event_id"]);
    assert_eq!(game.observation["current_player"], OWNER);
    assert_eq!(
        space(&game.observation, "forest")["accumulation"],
        json!({"wood":3})
    );
    checkpoint(game);
    retry(
        game,
        &["advance", "--id", &format!("golem-r{round}-second-before")],
    );
    at_stage(game, "goods_receive_body");
    retry(
        game,
        &["advance", "--id", &format!("golem-r{round}-second-receive")],
    );
    assert_eq!(stock(&game.observation, "wood"), wood + original + 3);
    at_stage(game, "handoff");
    checkpoint(game);
    retry(
        game,
        &["advance", "--id", &format!("golem-r{round}-handoff")],
    );
    let complete = observe(game, OWNER);
    assert!(stable(&complete));
    assert_eq!(complete["current_player"], 1);
    assert_eq!(
        complete["players"][OWNER]["workers"],
        json!(["forest", null])
    );
    assert_eq!(stock(&complete, "clay"), clay);
    let trace = &complete["trace"].as_array().unwrap()[trace_start..];
    assert_eq!(
        trace
            .iter()
            .filter(|event| event["stage"] == "worker_place_body")
            .count(),
        1
    );
    for stage in [
        "action_use_before",
        "action_use_after",
        "action_use_end",
        "goods_take_body",
        "goods_receive_body",
    ] {
        let events: Vec<_> = trace
            .iter()
            .filter(|event| event["stage"] == stage)
            .collect();
        assert_eq!(
            events.len(),
            2,
            "Golem did not produce two real {stage} operations"
        );
        assert_ne!(
            events[0]["operation"]["event_id"],
            events[1]["operation"]["event_id"]
        );
        assert_eq!(events[0]["work_turn"], events[1]["work_turn"]);
        assert_eq!(
            events[0]["action_cause"]["action_event_id"],
            first["action_event_id"]
        );
        assert_eq!(
            events[1]["action_cause"]["action_event_id"],
            second["action_event_id"]
        );
    }
    assert_eq!(
        trace
            .iter()
            .filter(|event| event["stage"] == "family_grow_body")
            .count(),
        0
    );
    assert_eq!(
        trace
            .iter()
            .filter(
                |event| event["stage"] == "card_payment_body" || event["stage"] == "payment_body"
            )
            .count(),
        0
    );
    let refills: Vec<_> = complete["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["round"] == round
                && event["boundary"].is_null()
                && event["result"]["type"] == "golem_refill"
        })
        .collect();
    assert_eq!(refills.len(), 1);
    assert_eq!(refills[0]["result"]["goods"], json!({"wood":3}));
}

#[test]
fn golem_normal_e_cz_hearth_paid_clay_two_rounds_retry_replay_and_last_undo() {
    let seed = normal_seed();
    assert_eq!(seed, 43);
    let mut game = Game::new_with_decks(seed, "e,cz");
    turn(&mut game, 1, 0);
    game.place("starting_player");
    turn(&mut game, 1, 1);
    game.place("p5_clay_3");
    turn(&mut game, 2, 0);
    game.place("p5_clay_3");
    turn(&mut game, 2, 1);
    assert_eq!(stock(&game.observation, "clay"), 6);
    game.place("major_or_minor");
    play(&mut game, HEARTH, 4, "golem-hearth");
    turn(&mut game, 3, 0);
    assert_eq!(stock(&game.observation, "clay"), 2);
    assert!(game.owned(HEARTH));
    game.place("starting_player");
    let source = play(&mut game, GOLEM, 2, "golem");
    assert_eq!(source["round"], 3);
    assert_eq!(stock(&game.observation, "clay"), 0);
    assert_eq!(stored(&game.observation), 2);
    assert!(game.owned(GOLEM));
    checkpoint(&mut game);

    fuel(&mut game, &source, 4, 2);
    repeat_forest(&mut game, 4, &source);
    fuel(&mut game, &source, 5, 1);
    turn(&mut game, 5, 0);
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    repeat_forest(&mut game, 5, &source);
    let complete = observe(&mut game, OWNER);
    assert_eq!(stored(&complete), 0);
    let fuel: Vec<_> = complete["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["source"] == source
                && event["result"]["change"]["type"] == "round_fuel"
        })
        .collect();
    assert_eq!(fuel.len(), 2);
    assert_eq!(
        fuel.iter()
            .map(|event| event["round"].clone())
            .collect::<Vec<_>>(),
        json!([4, 5]).as_array().unwrap().clone()
    );
    assert!(
        fuel.iter()
            .all(|event| event["result"]["good"] == "clay" && event["result"]["amount"] == 1)
    );
    assert_ne!(
        fuel[0]["operation"]["event_id"],
        fuel[1]["operation"]["event_id"]
    );
    checkpoint(&mut game);
    assert_replay(&mut game);
    assert_eq!(complete["undo_available_for"], OWNER);
    retry(
        &mut game,
        &["undo", "--player", "0", "--id", "golem-last-undo"],
    );
    let undone = checkpoint(&mut game);
    equal(
        &undone["state"],
        &before_last["state"],
        "last Undo changed the complete pre-repeat state",
    );
    equal(
        &game.cli_for(OWNER, &["record"]),
        &before_record,
        "last Undo retained repeated action decisions",
    );
    for (viewer, before) in before_views.iter().enumerate() {
        equal(
            &without_undo_ui(observe(&mut game, viewer)),
            before,
            "last Undo changed a complete pre-repeat observation",
        );
    }
}
