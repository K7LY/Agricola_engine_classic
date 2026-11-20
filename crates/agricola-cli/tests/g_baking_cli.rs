#[allow(dead_code)]
mod support;

use agricola_core::Command;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::Game;

const OWNER: usize = 0;
const DAUGHTER: &str = "108009";
const CAKE: &str = "108011";
const GREENGROCER: &str = "101168";
const CLAY_OVEN: &str = "101005";
const OTHER: usize = 1;
const FILLER: &[&str] = &[
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "p5_wood_4",
    "p5_reed_stone_wood",
    "grain_seeds",
    "p5_clay_3",
    "p5_build_room_or_traveling_players",
    "fishing",
];

fn stable(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}
fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}
fn observe(game: &mut Game, viewer: usize) -> Value {
    let reply = game.request(json!({"id":"g-baking-observe","method":"observe","player":viewer}));
    assert_eq!(reply["ok"], true);
    reply["result"].clone()
}
fn equal(left: &Value, right: &Value, context: &str) {
    assert!(left == right, "{context}");
}
fn next_command(view: &Value) -> Option<Value> {
    let actions = view["legal_actions"].as_array()?;
    ["advance","finish_timing","finish_action","finish_bake","choose_traveling_players"].iter()
        .find_map(|kind|actions.iter().find(|action|action["type"]==*kind)).cloned()
        .or_else(|| {
            let choices = view["timing"]["choices"].as_array()?;
            let choice = choices.iter().find(|choice| choice["execution"] == "mandatory")?;
            actions.iter().find(|action| action["type"] == "choose_effect" && action["key"] == choice["key"]).cloned()
        })
        .or_else(||actions.iter().find(|action|action["type"]=="choose_family_growth_destination" && action["destination"]=="supply").cloned())
        .or_else(|| actions.iter().filter(|action| action["type"] == "feed")
            .max_by_key(|action| action["food"].as_u64().unwrap()).cloned())
        .or_else(|| {
            let housing=&view["housing"];
            (!housing.is_null()).then(||json!({"type":"choose_housing","player":housing["player"],"plan":housing["recommended"]}))
        })
        .or_else(||actions.iter().find(|action|action["type"]=="choose_farm" && action["plan"]["type"]=="plow" && action["plan"]["cells"].as_array().is_some_and(|cells|cells.len()==1)).cloned())
        .or_else(||{
            let player=view["current_player"].as_u64()? as usize;
            let worker=view["worker_availability"][player].as_array()?.iter().position(|worker|worker["kind"]=="available")?;
            FILLER.iter().find_map(|space| actions.iter().find(|action|action["type"]=="place" && action["player"]==player && action["worker"]==worker && action["space"]==*space)).cloned()
        })
}
fn drive_until(game: &mut Game, goal: &str, stop: impl Fn(&Value) -> bool) {
    for _ in 0..3000 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(
            game.observation["round"].as_u64().unwrap() <= 4,
            "G baking route passed round4 before {goal}"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("G baking route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("G baking route exceeded its command bound before {goal}");
}
fn at_stage(game: &mut Game, stage: &str) {
    game.observe_decision();
    let action = game.observation["pending"]["action_event_id"]
        .as_u64()
        .expect("a local stage wait requires a real pending action");
    for _ in 0..128 {
        game.observe_decision();
        let view = &game.observation;
        assert_eq!(
            view["pending"]["action_event_id"].as_u64(),
            Some(action),
            "left action {action} before {stage}: {}",
            json!({
                "round":view["round"],"phase":view["phase"],"space":view["pending"]["space"],
                "stage":view["pending"]["next_stage"],"subject":view["lifecycle"]["subject"]["type"]
            })
        );
        if view["pending"]["next_stage"] == stage && view["lifecycle"].is_null() {
            return;
        }
        let command = next_command(view).unwrap_or_else(|| {
            panic!(
                "local action {action} cannot reach {stage}: {}",
                json!({
                    "space":view["pending"]["space"],"stage":view["pending"]["next_stage"],
                    "subject":view["lifecycle"]["subject"]["type"]
                })
            )
        });
        game.apply(command);
    }
    panic!("local action {action} exceeded its stage bound before {stage}");
}
fn finish(game: &mut Game) {
    drive_until(game, "completed real action", stable);
}
fn place(game: &mut Game, player: usize, worker: usize, space: &str, id: &str) {
    apply_cli(
        game,
        player,
        &[
            "place",
            "--player",
            &player.to_string(),
            "--worker",
            &worker.to_string(),
            "--space",
            space,
            "--id",
            id,
        ],
    );
}
fn apply_cli(game: &mut Game, player: usize, args: &[&str]) {
    game.cli_apply_for(player, args);
    game.restart();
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
        "lease_event_id",
        "jack_activation_event_id",
    ] {
        assert!(
            !wire.contains(private_id),
            "public decisions contain a private activation ID"
        );
    }
    let path = game.save.with_file_name("g-baking-public-record.json");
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
        while core.automatic_advance_available() {
            core.apply_bot(
                &format!("g-baking-public-replay-{next_id}"),
                Command::Advance,
            )
            .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("g-baking-public-replay-{next_id}"), command)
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

fn turn(game: &mut Game, player: usize, round: u8, used: usize) {
    drive_until(game, "settled person turn", |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == player
            && stable(view)
            && view["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|worker| !worker.is_null())
                .count()
                == used
    });
}

fn normal_deal(required: &[&str], decks: Vec<Deck>, csv: &str) -> Game {
    let required: Vec<CardId> = required.iter().map(|card| card.parse().unwrap()).collect();
    let seed = (0..16384)
        .find(|&seed| {
            let setup = agricola_core::Game::with_decks(seed, OWNER, decks.clone())
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            required
                .iter()
                .all(|card| setup.hands[OWNER].contains(card))
        })
        .expect("bounded natural deal containing the required paid occupations");
    Game::new_with_decks_and_starting_player(seed, csv, OWNER)
}

fn choose_card(game: &mut Game, card: &str, id: &str) {
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["type"] == "choose_card" && command["card"] == card),
        "the real decision must offer the selected card"
    );
    apply_cli(
        game,
        OWNER,
        &["choose-card", "--player", "0", "--card", card, "--id", id],
    );
}

fn commit_card(game: &mut Game, card: &str, payment: Value, label: &str) {
    at_stage(game, "action_choice");
    choose_card(game, card, &format!("{label}-choice"));
    if !payment.as_object().unwrap().is_empty() {
        at_stage(game, "card_payment_body");
        let actual = &game.observation["pending"]["card"]["payment"];
        assert!(
            actual == &payment,
            "ordinary card price changed for {card} ({label}): expected={payment}, actual={actual}"
        );
        checkpoint(game);
        apply_cli(
            game,
            OWNER,
            &["advance", "--id", &format!("{label}-payment")],
        );
    }
    at_stage(game, "card_body");
    let actual = &game.observation["pending"]["card"]["payment"];
    assert!(
        actual == &payment,
        "committed card price changed for {card} ({label}): expected={payment}, actual={actual}"
    );
    apply_cli(game, OWNER, &["advance", "--id", &format!("{label}-body")]);
}

fn last_undo(game: &mut Game, before: &Value, record: &Value, views: &[Value], id: &str) {
    apply_cli(game, OWNER, &["undo", "--player", "0", "--id", id]);
    let undone = checkpoint(game);
    equal(
        &undone["state"],
        &before["state"],
        "last Undo changed the full preceding State",
    );
    equal(
        &game.cli_for(OWNER, &["record"]),
        record,
        "last Undo changed the complete preceding record",
    );
    for (viewer, expected) in views.iter().enumerate() {
        equal(
            &without_undo_ui(observe(game, viewer)),
            expected,
            "last Undo changed a complete view",
        );
    }
}

fn retry_command(game: &mut Game, player: usize, id: &str, command: Value) {
    let request = json!({"id":id,"method":"apply","viewer":player,"command":command});
    let first = game.request(request.clone());
    assert_eq!(first["ok"], true, "observed command {id} was refused");
    let saved = fs::read(&game.save).unwrap();
    let durable: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(
        durable["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["id"] == id)
            .count(),
        1
    );
    equal(
        &game.request(request.clone()),
        &first,
        "same-ID delivery changed the accepted response",
    );
    game.apply_id(id, command);
    game.restart();
    equal(
        &game.request(request),
        &first,
        "restarted same-ID delivery changed the accepted response",
    );
    assert_eq!(fs::read(&game.save).unwrap(), saved);
}

fn card_bake(view: &Value, card: &str) -> bool {
    view["baking"]["player"] == OWNER
        && view["baking"]["source"] == json!({"kind":"card","card":card})
}

fn decline_card_bake(game: &mut Game, card: &str, label: &str) {
    drive_until(game, "the actual optional card baking offer", |view| {
        card_bake(view, card)
    });
    let before = observe(game, OWNER);
    assert_eq!(before["baking"]["may_decline"], true);
    assert_eq!(before["baking"]["baked_grain"], 0);
    assert!(before["baking"]["operation"].is_null());
    checkpoint(game);
    apply_cli(
        game,
        OWNER,
        &["finish-bake", "--player", "0", "--id", label],
    );
    let after = observe(game, OWNER);
    equal(
        &after["players"][OWNER]["inventory"],
        &before["players"][OWNER]["inventory"],
        "declining an unbegun baking opportunity must not consume grain or grant food",
    );
}

fn candidate(view: &Value, player: usize, worker: usize, space: &str) -> bool {
    view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|command| {
            command["type"] == "place"
                && command["player"] == player
                && command["worker"] == worker
                && command["space"] == space
        })
}

fn people(view: &Value, space: &str) -> Vec<Value> {
    view["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["id"] == space)
        .unwrap()["occupants"]
        .as_array()
        .unwrap()
        .clone()
}

fn daughter_permission(view: &Value, activation: &Value) {
    let proof = &view["pending"]["placement_permission"];
    assert_eq!(proof["type"], "source_access");
    assert_eq!(proof["kind"], "physical");
    assert_eq!(proof["source"]["card"], DAUGHTER);
    assert_eq!(proof["source"]["owner"], OWNER);
    equal(
        &proof["source"]["activation_event_id"],
        activation,
        "Daughter access lost its real paid occupation source",
    );
}

fn actual_farm(game: &mut Game, player: usize, kind: &str, label: &str) -> Value {
    at_stage(game, "action_choice");
    let command = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_farm"
                && command["player"] == player
                && command["plan"]["type"] == kind
                && (kind != "plow"
                    || command["plan"]["cells"]
                        .as_array()
                        .is_some_and(|cells| cells.len() == 1))
                && (kind != "sow"
                    || command["plan"]["plantings"]
                        .as_array()
                        .is_some_and(|plantings| {
                            plantings.len() == 1 && plantings[0]["crop"] == "grain"
                        }))
        })
        .expect("the actual action must offer its ordinary farm plan")
        .clone();
    let plan = command["plan"].clone();
    retry_command(game, player, &format!("{label}-choice"), command);
    at_stage(game, "farm_body");
    checkpoint(game);
    apply_cli(game, player, &["advance", "--id", &format!("{label}-body")]);
    finish(game);
    plan
}

#[test]
fn bakers_daughter_natural_paid_decline_foreign_grain_and_sow_bake_normal_cost_strict_replay_before_last_undo()
 {
    let mut game = normal_deal(&[DAUGHTER], vec![Deck::G], "g");
    turn(&mut game, OWNER, 1, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        "daughter-real-paid-occupation-place",
    );
    commit_card(&mut game, DAUGHTER, json!({"food":1}), "daughter-real-paid");
    decline_card_bake(&mut game, DAUGHTER, "daughter-decline-real-on-play-bake");
    finish(&mut game);
    let snapshot = checkpoint(&mut game);
    let activation = snapshot["state"]["card_table"]["activations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["card"] == DAUGHTER)
        .unwrap()["activation"]["event_id"]
        .clone();
    assert!(
        !observe(&mut game, OWNER)["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["operation"]["target"] == "bread-bake")
    );
    turn(&mut game, OTHER, 1, 0);
    place(
        &mut game,
        OTHER,
        0,
        "grain_seeds",
        "daughter-other-player-real-grain",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 1, 1);
    let before_grain = observe(&mut game, OWNER);
    assert!(candidate(&before_grain, OWNER, 1, "grain_seeds"));
    assert_eq!(
        people(&before_grain, "grain_seeds"),
        vec![json!({"player":OTHER,"worker":{"kind":"family","index":0}})]
    );
    place(
        &mut game,
        OWNER,
        1,
        "grain_seeds",
        "daughter-real-foreign-grain-reuse",
    );
    at_stage(&mut game, "worker_place_body");
    daughter_permission(&game.observation, &activation);
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "daughter-foreign-grain-place-body"],
    );
    finish(&mut game);
    let grain = observe(&mut game, OWNER);
    assert_eq!(
        stock(&grain, OWNER, "grain"),
        stock(&before_grain, OWNER, "grain") + 1
    );
    assert_eq!(
        stock(&grain, OWNER, "food"),
        stock(&before_grain, OWNER, "food")
    );
    assert_eq!(people(&grain, "grain_seeds").len(), 2);
    turn(&mut game, OWNER, 2, 0);
    place(
        &mut game,
        OWNER,
        0,
        "grain_seeds",
        "daughter-real-own-first-grain",
    );
    finish(&mut game);
    turn(&mut game, OTHER, 2, 0);
    place(
        &mut game,
        OTHER,
        0,
        "plow_field",
        "daughter-other-player-real-empty-field-place",
    );
    actual_farm(&mut game, OTHER, "plow", "daughter-other-player-real-plow");
    turn(&mut game, OWNER, 2, 1);
    assert!(!candidate(&game.observation, OWNER, 1, "grain_seeds"));
    reject(
        &mut game,
        "daughter-own-grain-space-reuse-rejected",
        json!({"type":"place","player":OWNER,"worker":1,"space":"grain_seeds"}),
    );
    place(&mut game, OWNER, 1, "p5_clay_3", "daughter-real-oven-clay");
    finish(&mut game);
    turn(&mut game, OWNER, 3, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_reed_stone_wood",
        "daughter-real-oven-stone",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 3, 1);
    place(
        &mut game,
        OWNER,
        1,
        "fishing",
        "daughter-third-round-real-person",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 4, 0);
    assert!(candidate(&game.observation, OWNER, 0, "major_or_minor"));
    place(
        &mut game,
        OWNER,
        0,
        "major_or_minor",
        "daughter-real-oven-opportunity",
    );
    commit_card(
        &mut game,
        CLAY_OVEN,
        json!({"clay":3,"stone":1}),
        "daughter-real-ordinary-oven-cost",
    );
    decline_card_bake(
        &mut game,
        CLAY_OVEN,
        "daughter-decline-real-oven-on-play-bake",
    );
    finish(&mut game);
    turn(&mut game, OTHER, 4, 0);
    place(
        &mut game,
        OTHER,
        0,
        "sow_and_bake",
        "daughter-other-player-real-sow-bake-place",
    );
    let other_sow = actual_farm(&mut game, OTHER, "sow", "daughter-other-player-real-sow");
    let other = observe(&mut game, OTHER);
    let foreign_sow = other["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["actor"] == OTHER
                && event["stage"] == "farm_body"
                && event["farm"]["plan"] == other_sow
        })
        .unwrap();
    assert_eq!(foreign_sow["farm"]["cost"], json!({"grain":1}));
    turn(&mut game, OWNER, 4, 1);
    let before = observe(&mut game, OWNER);
    assert_eq!(stock(&before, OWNER, "grain"), 2);
    assert!(candidate(&before, OWNER, 1, "sow_and_bake"));
    assert_eq!(
        people(&before, "sow_and_bake"),
        vec![json!({"player":OTHER,"worker":{"kind":"family","index":0}})]
    );
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    place(
        &mut game,
        OWNER,
        1,
        "sow_and_bake",
        "daughter-real-foreign-sow-bake-reuse",
    );
    at_stage(&mut game, "worker_place_body");
    daughter_permission(&game.observation, &activation);
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "daughter-foreign-sow-bake-place-body"],
    );
    at_stage(&mut game, "action_choice");
    reject(
        &mut game,
        "daughter-cannot-skip-sow-and-bake-both",
        json!({"type":"finish_action","player":OWNER}),
    );
    apply_cli(
        &mut game,
        OWNER,
        &[
            "begin-bake",
            "--player",
            "0",
            "--card",
            CLAY_OVEN,
            "--recipe-index",
            "0",
            "--units",
            "1",
            "--id",
            "daughter-real-action-bake-choice",
        ],
    );
    drive_until(
        &mut game,
        "the ordinary oven's actual grain conversion Body",
        |view| {
            view["lifecycle"]["subject"]["type"] == "card_conversion"
                && view["lifecycle"]["boundary"].is_null()
        },
    );
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &[
            "advance",
            "--id",
            "daughter-real-action-bake-conversion-body",
        ],
    );
    drive_until(&mut game, "the active ordinary baking operation", |view| {
        view["baking"]["player"] == OWNER && view["baking"]["baked_grain"] == 1
    });
    let baked = observe(&mut game, OWNER);
    assert_eq!(
        baked["baking"]["source"],
        json!({"kind":"action_space","space":"sow_and_bake"})
    );
    assert_eq!(baked["baking"]["may_decline"], false);
    let operation = baked["baking"]["operation"].clone();
    assert!(!operation.is_null());
    assert_eq!(
        stock(&baked, OWNER, "grain"),
        stock(&before, OWNER, "grain") - 1
    );
    assert_eq!(
        stock(&baked, OWNER, "food"),
        stock(&before, OWNER, "food") + 5
    );
    reject(
        &mut game,
        "daughter-ordinary-oven-quota-preserved",
        json!({"type":"convert_card","player":OWNER,
        "card":CLAY_OVEN,"recipe_index":0,"units":1}),
    );
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &[
            "finish-bake",
            "--player",
            "0",
            "--id",
            "daughter-finish-real-action-bake",
        ],
    );
    finish(&mut game);
    let completed = observe(&mut game, OWNER);
    assert_eq!(people(&completed, "sow_and_bake").len(), 2);
    assert_eq!(stock(&completed, OWNER, "grain"), 1);
    assert_eq!(
        stock(&completed, OWNER, "food"),
        stock(&before, OWNER, "food") + 5
    );
    equal(
        &completed["players"][OTHER]["farm"],
        &before["players"][OTHER]["farm"],
        "Daughter must not sow or alter the other player's farm",
    );
    let actual_bakes: Vec<_> = completed["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["boundary"] == "after" && event["result"]["type"] == "baking")
        .collect();
    assert_eq!(actual_bakes.len(), 1);
    equal(
        &actual_bakes[0]["operation"],
        &operation,
        "the actual bread result must belong to this occupied action's own bake",
    );
    assert_eq!(actual_bakes[0]["result"]["grain"], 1);
    assert_eq!(
        actual_bakes[0]["result"]["source"],
        json!({"kind":"action_space","space":"sow_and_bake"})
    );
    checkpoint(&mut game);
    assert_replay(&mut game);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "daughter-last-real-occupied-bake-undo",
    );
    assert_eq!(stock(&observe(&mut game, OWNER), OWNER, "grain"), 2);
}

#[test]
fn carrot_cake_baker_natural_paid_actual_vegetable_conversion_optional_bake_decline_strict_replay_before_last_undo()
 {
    let mut game = normal_deal(&[GREENGROCER, CAKE], vec![Deck::E, Deck::G], "e,g");
    turn(&mut game, OWNER, 1, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        "cake-real-greengrocer-place",
    );
    commit_card(
        &mut game,
        GREENGROCER,
        json!({"food":1}),
        "cake-real-paid-greengrocer",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 1, 1);
    place(
        &mut game,
        OWNER,
        1,
        "grain_seeds",
        "cake-real-grain-and-greengrocer-vegetable",
    );
    finish(&mut game);
    let crops = observe(&mut game, OWNER);
    assert_eq!(stock(&crops, OWNER, "grain"), 1);
    assert_eq!(stock(&crops, OWNER, "vegetable"), 1);
    turn(&mut game, OWNER, 2, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        "cake-real-occupation-place",
    );
    commit_card(&mut game, CAKE, json!({"food":1}), "cake-real-paid");
    finish(&mut game);
    turn(&mut game, OWNER, 2, 1);
    let before = observe(&mut game, OWNER);
    assert_eq!(stock(&before, OWNER, "food"), 0);
    let conversion = before["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "convert_card"
                && command["card"] == CAKE
                && command["recipe_index"] == 0
                && command["units"] == 1
        })
        .expect("the real paid Cake occupation can convert the held vegetable")
        .clone();
    let mut zero = conversion.clone();
    zero["units"] = json!(0);
    reject(&mut game, "cake-zero-vegetable-conversion-rejected", zero);
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    retry_command(
        &mut game,
        OWNER,
        "cake-real-vegetable-conversion-choice",
        conversion,
    );
    drive_until(
        &mut game,
        "Cake's actual vegetable conversion Body",
        |view| {
            view["lifecycle"]["subject"]["type"] == "card_conversion"
                && view["lifecycle"]["boundary"].is_null()
        },
    );
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "cake-real-vegetable-conversion-body"],
    );
    drive_until(
        &mut game,
        "the earned optional Cake bake reaction",
        |view| {
            view["timing"]["choices"]
                .as_array()
                .is_some_and(|choices| choices.iter().any(|choice| choice["source_card"] == CAKE))
        },
    );
    let earned = observe(&mut game, OWNER);
    assert_eq!(stock(&earned, OWNER, "vegetable"), 0);
    assert_eq!(stock(&earned, OWNER, "food"), 2);
    assert_eq!(stock(&earned, OWNER, "grain"), 1);
    let converted: Vec<_> = earned["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "card_conversion"
                && event["result"]["source_card"] == CAKE
        })
        .collect();
    assert_eq!(converted.len(), 1);
    assert_eq!(converted[0]["result"]["input"], json!({"vegetable":1}));
    assert_eq!(converted[0]["result"]["output"], json!({"food":2}));
    equal(
        &earned["timing"]["operation"]["event_id"],
        &converted[0]["operation"]["event_id"],
        "Cake's extra bake must be earned by the actual completed vegetable conversion",
    );
    let key = earned["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == CAKE)
        .unwrap()["key"]
        .clone();
    checkpoint(&mut game);
    retry_command(
        &mut game,
        OWNER,
        "cake-accept-earned-optional-bake",
        json!({"type":"choose_effect","player":OWNER,"key":key}),
    );
    drive_until(
        &mut game,
        "Cake's real optional no-equipment baking offer",
        |view| card_bake(view, CAKE),
    );
    let offer = observe(&mut game, OWNER);
    assert!(
        !offer["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["type"] == "begin_bake")
    );
    reject(
        &mut game,
        "cake-is-an-occupation-not-a-bread-equipment",
        json!({"type":"begin_bake","player":OWNER,
        "card":CAKE,"recipe_index":0,"units":1}),
    );
    decline_card_bake(&mut game, CAKE, "cake-decline-earned-real-bake");
    finish(&mut game);
    let completed = observe(&mut game, OWNER);
    assert_eq!(stock(&completed, OWNER, "vegetable"), 0);
    assert_eq!(stock(&completed, OWNER, "food"), 2);
    assert_eq!(stock(&completed, OWNER, "grain"), 1);
    assert!(completed["baking"].is_null());
    assert!(
        !completed["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["operation"]["target"] == "bread-bake")
    );
    checkpoint(&mut game);
    assert_replay(&mut game);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "cake-last-real-conversion-and-decline-undo",
    );
    let undone = observe(&mut game, OWNER);
    assert_eq!(stock(&undone, OWNER, "vegetable"), 1);
    assert_eq!(stock(&undone, OWNER, "food"), 0);
    assert_eq!(stock(&undone, OWNER, "grain"), 1);
}
