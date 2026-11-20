#[allow(dead_code)]
mod support;

use agricola_core::Command;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::Game;

const OWNER: usize = 0;
const HELPER: &str = "108031";
const UNDERSTUDY: &str = "108056";
const BUILDER: usize = 1;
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
    let reply =
        game.request(json!({"id":"g-occupied-spaces-observe","method":"observe","player":viewer}));
    assert_eq!(reply["ok"], true);
    reply["result"].clone()
}
fn equal(left: &Value, right: &Value, context: &str) {
    assert!(left == right, "{context}");
}
fn next_command(view: &Value) -> Option<Value> {
    let actions = view["legal_actions"].as_array()?;
    ["advance","finish_timing","finish_action","choose_traveling_players"].iter()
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
    for _ in 0..1800 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(
            game.observation["round"].as_u64().unwrap() <= 3,
            "G occupied-space route passed round3 before {goal}"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("G occupied-space route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("G occupied-space route exceeded its command bound before {goal}");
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
    let path = game
        .save
        .with_file_name("g-occupied-spaces-public-record.json");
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
                &format!("g-occupied-spaces-public-replay-{next_id}"),
                Command::Advance,
            )
            .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(
                &format!("g-occupied-spaces-public-replay-{next_id}"),
                command,
            )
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

fn normal_deal(card: &str) -> Game {
    let card: CardId = card.parse().unwrap();
    let seed = (0..1024)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, OWNER, vec![Deck::G])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap()
                .hands[OWNER]
                .contains(&card)
        })
        .expect("bounded natural G deal containing the paid occupation");
    Game::new_with_decks_and_starting_player(seed, "g", OWNER)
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

fn occupants(view: &Value, space: &str) -> Vec<Value> {
    view["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["id"] == space)
        .expect("the actual action space must be public")["occupants"]
        .as_array()
        .unwrap()
        .clone()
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

fn physical_permission(view: &Value, card: &str, expected_activation: &Value) {
    let proof = &view["pending"]["placement_permission"];
    assert_eq!(proof["type"], "source_access");
    assert_eq!(proof["kind"], "physical");
    assert_eq!(proof["source"]["card"], card);
    assert_eq!(proof["source"]["owner"], OWNER);
    equal(
        &proof["source"]["activation_event_id"],
        expected_activation,
        "the accepted occupied-space placement must retain the exact paid occupation activation",
    );
}

fn paid_occupation(game: &mut Game, card: &str, label: &str) -> Value {
    turn(game, OWNER, 1, 0);
    let before = observe(game, OWNER);
    place(
        game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        &format!("{label}-place"),
    );
    commit_card(game, card, json!({"food":1}), label);
    finish(game);
    let played = observe(game, OWNER);
    assert_eq!(
        stock(&played, OWNER, "food"),
        stock(&before, OWNER, "food") - 1
    );
    assert!(
        played["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(card))
    );
    let snapshot = checkpoint(game);
    snapshot["state"]["card_table"]["activations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["card"] == card)
        .unwrap()["activation"]["event_id"]
        .clone()
}

fn ordinary_stable(game: &mut Game, player: usize, label: &str) -> Value {
    at_stage(game, "action_choice");
    let before = observe(game, player);
    let command = before["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_farm"
                && command["player"] == player
                && command["plan"]["type"] == "build"
                && command["plan"]["rooms"]
                    .as_array()
                    .is_some_and(Vec::is_empty)
                && command["plan"]["stables"]
                    .as_array()
                    .is_some_and(|stables| stables.len() == 1)
        })
        .expect("the real combined action offers one normally paid stable")
        .clone();
    let plan = command["plan"].clone();
    retry_command(game, player, &format!("{label}-choice"), command);
    at_stage(game, "payment_body");
    checkpoint(game);
    apply_cli(
        game,
        player,
        &["advance", "--id", &format!("{label}-wood-payment-body")],
    );
    let paid = observe(game, player);
    assert_eq!(
        stock(&paid, player, "wood"),
        stock(&before, player, "wood") - 2
    );
    equal(
        &paid["players"][player]["farm"]["stables"],
        &before["players"][player]["farm"]["stables"],
        "ordinary stable payment must precede physical construction",
    );
    at_stage(game, "farm_body");
    checkpoint(game);
    apply_cli(
        game,
        player,
        &["advance", "--id", &format!("{label}-stable-body")],
    );
    finish(game);
    let built = observe(game, player);
    assert_eq!(
        built["players"][player]["farm"]["stables"]
            .as_array()
            .unwrap()
            .len(),
        before["players"][player]["farm"]["stables"]
            .as_array()
            .unwrap()
            .len()
            + 1
    );
    assert_eq!(
        stock(&built, player, "wood"),
        stock(&before, player, "wood") - 2
    );
    let bodies: Vec<_> = built["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "farm_body"
                && event["actor"] == player
                && event["farm"]["plan"] == plan
        })
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["operation"]["target"], "stable-build");
    assert_eq!(bodies[0]["farm"]["cost"], json!({"wood":2}));
    plan
}

#[test]
fn understudy_natural_paid_play_second_own_family_receipt_and_strict_replay_before_last_undo() {
    let mut game = normal_deal(UNDERSTUDY);
    let activation = paid_occupation(&mut game, UNDERSTUDY, "understudy-real-paid");
    turn(&mut game, OWNER, 1, 1);
    place(
        &mut game,
        OWNER,
        1,
        "grain_seeds",
        "understudy-first-round-real-filler",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 2, 0);
    place(
        &mut game,
        OWNER,
        0,
        "day_laborer",
        "understudy-first-family-real-day-laborer",
    );
    finish(&mut game);
    let first = observe(&mut game, OWNER);
    let first_food = stock(&first, OWNER, "food");
    assert_eq!(first_food, 3);
    assert_eq!(
        occupants(&first, "day_laborer"),
        vec![json!({"player":OWNER,"worker":{"kind":"family","index":0}})]
    );
    turn(&mut game, BUILDER, 2, 0);
    place(
        &mut game,
        BUILDER,
        0,
        "p5_reed_stone_wood",
        "understudy-real-foreign-direct-goods-occupant",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 2, 1);
    let before = observe(&mut game, OWNER);
    assert_eq!(stock(&before, OWNER, "food"), first_food);
    assert!(candidate(&before, OWNER, 1, "day_laborer"));
    assert!(!candidate(&before, OWNER, 1, "p5_reed_stone_wood"));
    reject(
        &mut game,
        "understudy-foreign-occupant-rejected",
        json!({
        "type":"place","player":OWNER,"worker":1,"space":"p5_reed_stone_wood"}),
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
        "day_laborer",
        "understudy-second-family-reuse-choice",
    );
    at_stage(&mut game, "worker_place_body");
    physical_permission(&game.observation, UNDERSTUDY, &activation);
    assert_eq!(occupants(&game.observation, "day_laborer").len(), 1);
    let turn = game.observation["pending"]["work_turn_event_id"].clone();
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "understudy-second-family-place-body"],
    );
    at_stage(&mut game, "goods_receive_body");
    assert_eq!(stock(&observe(&mut game, OWNER), OWNER, "food"), first_food);
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &[
            "advance",
            "--id",
            "understudy-second-real-food-receive-body",
        ],
    );
    finish(&mut game);
    let completed = observe(&mut game, OWNER);
    assert_eq!(stock(&completed, OWNER, "food"), first_food + 2);
    let people = occupants(&completed, "day_laborer");
    assert_eq!(people.len(), 2);
    for index in [0, 1] {
        assert!(people.contains(&json!({"player":OWNER,"worker":{"kind":"family","index":index}})));
    }
    let receipts: Vec<_> = completed["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "goods_receive_body"
                && event["actor"] == OWNER
                && event["space"] == "day_laborer"
                && event["work_turn"]["event_id"] == turn
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["goods"].as_array().unwrap().len(), 1);
    assert_eq!(receipts[0]["goods"][0]["goods"], json!({"food":2}));
    assert_eq!(receipts[0]["goods"][0]["from"]["kind"], "general_stock");
    assert_eq!(receipts[0]["goods"][0]["cause"]["space"], "day_laborer");
    let both_receipts: Vec<_> = completed["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "goods_receive_body"
                && event["actor"] == OWNER
                && event["space"] == "day_laborer"
        })
        .collect();
    assert_eq!(both_receipts.len(), 2);
    assert!(
        both_receipts
            .iter()
            .all(|event| event["goods"][0]["goods"] == json!({"food":2}))
    );
    assert_ne!(
        both_receipts[0]["goods"][0]["bundle_id"],
        both_receipts[1]["goods"][0]["bundle_id"]
    );
    checkpoint(&mut game);
    assert_replay(&mut game);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "understudy-last-real-second-use-undo",
    );
    let undone = observe(&mut game, OWNER);
    assert_eq!(stock(&undone, OWNER, "food"), first_food);
    assert_eq!(occupants(&undone, "day_laborer").len(), 1);
    assert!(candidate(&undone, OWNER, 1, "day_laborer"));
}

#[test]
fn helper_natural_paid_play_own_rejection_foreign_occupied_stable_normal_cost_and_strict_replay_before_last_undo()
 {
    let mut game = normal_deal(HELPER);
    let activation = paid_occupation(&mut game, HELPER, "helper-real-paid");
    turn(&mut game, BUILDER, 1, 0);
    place(
        &mut game,
        BUILDER,
        0,
        "forest",
        "helper-future-foreign-builder-real-wood",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 1, 1);
    place(
        &mut game,
        OWNER,
        1,
        "p5_wood_4",
        "helper-own-first-real-four-wood",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 2, 0);
    place(
        &mut game,
        OWNER,
        0,
        "build_rooms_or_stables",
        "helper-own-unoccupied-building-place",
    );
    ordinary_stable(&mut game, OWNER, "helper-own-first-stable");
    turn(&mut game, OWNER, 2, 1);
    let own = observe(&mut game, OWNER);
    assert_eq!(stock(&own, OWNER, "wood"), 2);
    assert_eq!(
        occupants(&own, "build_rooms_or_stables"),
        vec![json!({"player":OWNER,"worker":{"kind":"family","index":0}})]
    );
    assert!(!candidate(&own, OWNER, 1, "build_rooms_or_stables"));
    reject(
        &mut game,
        "helper-affordable-own-occupied-build-rejected",
        json!({
        "type":"place","player":OWNER,"worker":1,"space":"build_rooms_or_stables"}),
    );
    place(
        &mut game,
        OWNER,
        1,
        "p5_wood_4",
        "helper-second-real-four-wood",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 3, 0);
    place(
        &mut game,
        OWNER,
        0,
        "day_laborer",
        "helper-third-round-real-first-person",
    );
    finish(&mut game);
    turn(&mut game, BUILDER, 3, 0);
    place(
        &mut game,
        BUILDER,
        0,
        "build_rooms_or_stables",
        "helper-foreign-first-building-place",
    );
    ordinary_stable(&mut game, BUILDER, "helper-foreign-builder-normal-stable");
    turn(&mut game, OWNER, 3, 1);
    let before = observe(&mut game, OWNER);
    assert_eq!(stock(&before, OWNER, "wood"), 6);
    assert_eq!(
        before["players"][OWNER]["farm"]["stables"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        before["players"][BUILDER]["farm"]["stables"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        occupants(&before, "build_rooms_or_stables"),
        vec![json!({"player":BUILDER,"worker":{"kind":"family","index":0}})]
    );
    assert!(candidate(&before, OWNER, 1, "build_rooms_or_stables"));
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    place(
        &mut game,
        OWNER,
        1,
        "build_rooms_or_stables",
        "helper-reuse-actual-foreign-building-place",
    );
    at_stage(&mut game, "worker_place_body");
    physical_permission(&game.observation, HELPER, &activation);
    assert_eq!(
        occupants(&game.observation, "build_rooms_or_stables").len(),
        1
    );
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "helper-foreign-occupied-place-body"],
    );
    let plan = ordinary_stable(&mut game, OWNER, "helper-foreign-occupied-normal-stable");
    let completed = observe(&mut game, OWNER);
    assert_eq!(stock(&completed, OWNER, "wood"), 4);
    assert_eq!(
        stock(&completed, OWNER, "food"),
        stock(&before, OWNER, "food")
    );
    assert_eq!(
        completed["players"][OWNER]["farm"]["stables"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    equal(
        &completed["players"][BUILDER]["farm"],
        &before["players"][BUILDER]["farm"],
        "Helper's reuse must build on the visitor's own farm",
    );
    let people = occupants(&completed, "build_rooms_or_stables");
    assert_eq!(people.len(), 2);
    assert!(people.contains(&json!({"player":BUILDER,"worker":{"kind":"family","index":0}})));
    assert!(people.contains(&json!({"player":OWNER,"worker":{"kind":"family","index":1}})));
    let body = completed["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["stage"] == "farm_body"
                && event["actor"] == OWNER
                && event["farm"]["plan"] == plan
        })
        .unwrap();
    assert_eq!(body["space"], "build_rooms_or_stables");
    assert_eq!(body["farm"]["cost"], json!({"wood":2}));
    checkpoint(&mut game);
    assert_replay(&mut game);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "helper-last-real-occupied-building-undo",
    );
    let undone = observe(&mut game, OWNER);
    assert_eq!(stock(&undone, OWNER, "wood"), 6);
    assert_eq!(
        undone["players"][OWNER]["farm"]["stables"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(occupants(&undone, "build_rooms_or_stables").len(), 1);
    assert!(candidate(&undone, OWNER, 1, "build_rooms_or_stables"));
}
