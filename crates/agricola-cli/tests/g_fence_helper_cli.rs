#[allow(dead_code)]
mod support;

use agricola_core::Command;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::Game;

const OWNER: usize = 0;
const HELPER: &str = "108016";
const MINI_PASTURE: &str = "101040";
const BUILDER: usize = 1;
const CARD_RECIPIENT: usize = 2;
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
        game.request(json!({"id":"g-fence-helper-observe","method":"observe","player":viewer}));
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
    for _ in 0..1600 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(
            game.observation["round"].as_u64().unwrap() <= 1,
            "G Fence Helper route passed round1 before {goal}"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("G Fence Helper route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("G Fence Helper route exceeded its command bound before {goal}");
}
fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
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
        .with_file_name("g-fence-helper-public-record.json");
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
                &format!("g-fence-helper-public-replay-{next_id}"),
                Command::Advance,
            )
            .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("g-fence-helper-public-replay-{next_id}"), command)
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

fn normal_deal() -> Game {
    let helper: CardId = HELPER.parse().unwrap();
    let mini: CardId = MINI_PASTURE.parse().unwrap();
    let seed = (0..32768)
        .find(|&seed| {
            let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::G])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            setup.hands[OWNER].contains(&helper) && setup.hands[BUILDER].contains(&mini)
        })
        .expect("bounded natural E+G deal with Helper and Mini Pasture in distinct seats");
    Game::new_with_decks_and_starting_player(seed, "e,g", OWNER)
}

fn choose_card(game: &mut Game, player: usize, card: &str, id: &str) {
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
        player,
        &[
            "choose-card",
            "--player",
            &player.to_string(),
            "--card",
            card,
            "--id",
            id,
        ],
    );
}

fn commit_card(game: &mut Game, player: usize, card: &str, payment: Value, label: &str) {
    at_stage(game, "action_choice");
    choose_card(game, player, card, &format!("{label}-choice"));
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
            player,
            &["advance", "--id", &format!("{label}-payment")],
        );
    }
    at_stage(game, "card_body");
    let actual = &game.observation["pending"]["card"]["payment"];
    assert!(
        actual == &payment,
        "committed card price changed for {card} ({label}): expected={payment}, actual={actual}"
    );
    apply_cli(game, player, &["advance", "--id", &format!("{label}-body")]);
}

fn offered(view: &Value, card: &str) -> bool {
    view["timing"]["choices"]
        .as_array()
        .is_some_and(|choices| choices.iter().any(|choice| choice["source_card"] == card))
}

fn effect_key(view: &Value, card: &str) -> Value {
    view["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == card)
        .unwrap()["key"]
        .clone()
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

fn four_edge_fence(view: &Value, player: usize) -> Value {
    view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_farm"
                && command["player"] == player
                && command["plan"]["type"] == "fence"
                && command["plan"]["edges"]
                    .as_array()
                    .is_some_and(|edges| edges.len() == 4)
        })
        .expect("a real four-edge pasture must be an observed legal farm plan")
        .clone()
}

fn fence_count(view: &Value, player: usize) -> usize {
    view["players"][player]["farm"]["fences"]
        .as_array()
        .unwrap()
        .len()
}

fn fence_body(view: &Value, player: usize) -> Value {
    let bodies: Vec<_> = view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == player
                && event["stage"] == "farm_body"
                && event["operation"]["target"] == "fence-build"
        })
        .collect();
    assert_eq!(bodies.len(), 1, "one real fence Body for player {player}");
    bodies[0].clone()
}

fn mini_circulation_count(table: &Value) -> usize {
    ["hands", "owned"]
        .into_iter()
        .flat_map(|location| table[location].as_array().unwrap().iter())
        .flat_map(|cards| cards.as_array().unwrap().iter())
        .filter(|card| **card == MINI_PASTURE)
        .count()
}

#[test]
fn fence_helper_natural_minipasture_transfer_paid_fences_strict_replay_before_last_fence_undo() {
    let mut game = normal_deal();
    turn(&mut game, OWNER, 1, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        "helper-real-paid-occupation-place",
    );
    commit_card(
        &mut game,
        OWNER,
        HELPER,
        json!({"food":1}),
        "helper-ordinary-occupation-fee",
    );
    finish(&mut game);
    assert!(
        observe(&mut game, OWNER)["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(HELPER))
    );
    turn(&mut game, OWNER, 1, 1);
    place(&mut game, OWNER, 1, "p5_wood_4", "helper-real-four-wood");
    finish(&mut game);
    turn(&mut game, BUILDER, 1, 1);
    let before_card = observe(&mut game, BUILDER);
    assert!(
        !observe(&mut game, CARD_RECIPIENT)["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(MINI_PASTURE))
    );
    assert_eq!(stock(&before_card, OWNER, "food"), 1);
    assert_eq!(stock(&before_card, OWNER, "wood"), 4);
    assert_eq!(stock(&before_card, BUILDER, "wood"), 0);
    place(
        &mut game,
        BUILDER,
        1,
        "starting_player",
        "mini-pasture-real-minor-opportunity",
    );
    commit_card(
        &mut game,
        BUILDER,
        MINI_PASTURE,
        json!({"food":2}),
        "mini-pasture-ordinary-card-price",
    );
    drive_until(
        &mut game,
        "Mini Pasture's real free fencing child",
        |view| {
            view["pending"]["player"] == BUILDER
                && view["pending"]["space"] == "farm_grant"
                && view["pending"]["next_stage"] == "action_choice"
                && view["lifecycle"].is_null()
        },
    );
    let child = observe(&mut game, BUILDER);
    assert_eq!(
        stock(&child, BUILDER, "food"),
        stock(&before_card, BUILDER, "food") - 2
    );
    assert_eq!(fence_count(&child, BUILDER), 0);
    checkpoint(&mut game);
    let mini_plan = four_edge_fence(&child, BUILDER);
    retry_command(
        &mut game,
        BUILDER,
        "mini-pasture-real-free-fence-choice",
        mini_plan.clone(),
    );
    at_stage(&mut game, "farm_body");
    assert_eq!(game.observation["pending"]["player"], BUILDER);
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        BUILDER,
        &["advance", "--id", "mini-pasture-real-free-fence-body"],
    );
    drive_until(
        &mut game,
        "Helper after another player's actual free fence build",
        |view| offered(view, HELPER),
    );
    let offer = observe(&mut game, OWNER);
    assert_eq!(offer["timing"]["operation"]["target"], "fence-build");
    assert_eq!(offer["timing"]["boundary"], "after");
    assert_eq!(fence_count(&offer, BUILDER), 4);
    assert_eq!(fence_count(&offer, OWNER), 0);
    assert_eq!(stock(&offer, BUILDER, "wood"), 0);
    let mini_body = fence_body(&offer, BUILDER);
    assert_eq!(mini_body["farm"]["plan"], mini_plan["plan"]);
    assert_eq!(mini_body["farm"]["cost"], json!({}));
    assert_eq!(mini_body["farm"]["result"]["before"]["fences"], json!([]));
    assert_eq!(
        mini_body["farm"]["result"]["after"]["fences"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let trigger = offer["timing"]["operation"]["event_id"].clone();
    equal(
        &mini_body["operation"]["event_id"],
        &trigger,
        "Helper must observe the committed Mini Pasture fence operation",
    );
    let key = effect_key(&offer, HELPER);
    let before_last = checkpoint(&mut game);
    let mini_activation = before_last["state"]["card_table"]["activations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["card"] == MINI_PASTURE)
        .unwrap()
        .clone();
    assert_eq!(
        mini_circulation_count(&before_last["state"]["card_table"]),
        1
    );
    assert!(
        offer["cards"]["owned"][BUILDER]
            .as_array()
            .unwrap()
            .contains(&json!(MINI_PASTURE))
    );
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    reject(
        &mut game,
        "helper-wrong-reactor-rejected",
        json!({"type":"choose_effect","player":BUILDER,"key":key}),
    );
    retry_command(
        &mut game,
        OWNER,
        "helper-accept-transfer-once",
        json!({"type":"choose_effect","player":OWNER,"key":key}),
    );
    at_stage(&mut game, "action_choice");
    let granted = observe(&mut game, OWNER);
    assert_eq!(granted["pending"]["space"], "farm_grant");
    assert_eq!(granted["pending"]["player"], OWNER);
    assert_eq!(stock(&granted, OWNER, "food"), 0);
    assert_eq!(
        stock(&granted, BUILDER, "food"),
        stock(&offer, BUILDER, "food") + 1
    );
    assert_eq!(stock(&granted, OWNER, "wood"), 4);
    let transfers: Vec<_> = granted["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["boundary"].is_null() && event["result"]["type"] == "player_transfer")
        .collect();
    assert_eq!(transfers.len(), 1);
    let transfer = transfers[0];
    assert_eq!(transfer["actor"], OWNER);
    assert_eq!(transfer["operation"]["target"], "goods-transfer");
    equal(
        &transfer["operation"]["parent_event_id"],
        &trigger,
        "the Food fee must belong to the actual builder's fence operation",
    );
    assert_eq!(transfer["subject"]["type"], "ability_payment");
    assert_eq!(transfer["subject"]["goods"], json!({"food":1}));
    equal(
        &transfer["subject"]["source"]["key"],
        &key,
        "the fee lost its accepted physical Helper source",
    );
    assert_eq!(transfer["subject"]["source"]["source"]["kind"], "physical");
    assert_eq!(
        transfer["subject"]["source"]["source"]["source"]["card"],
        HELPER
    );
    assert_eq!(transfer["result"]["recipient"], BUILDER);
    assert_eq!(transfer["result"]["goods"], json!({"food":1}));
    checkpoint(&mut game);
    let helper_plan = four_edge_fence(&granted, OWNER);
    let mut empty = helper_plan.clone();
    empty["plan"]["edges"] = json!([]);
    reject(&mut game, "helper-empty-fence-plan-rejected", empty);
    retry_command(
        &mut game,
        OWNER,
        "helper-ordinary-four-fence-choice",
        helper_plan.clone(),
    );
    at_stage(&mut game, "payment_body");
    assert_eq!(stock(&observe(&mut game, OWNER), OWNER, "wood"), 4);
    assert_eq!(fence_count(&game.observation, OWNER), 0);
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "helper-ordinary-four-wood-payment-body"],
    );
    assert_eq!(stock(&observe(&mut game, OWNER), OWNER, "wood"), 0);
    assert_eq!(fence_count(&game.observation, OWNER), 0);
    at_stage(&mut game, "farm_body");
    let helper_action = game.observation["pending"]["action_event_id"].clone();
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "helper-actual-four-fence-body"],
    );
    finish(&mut game);
    let completed = observe(&mut game, OWNER);
    assert_eq!(fence_count(&completed, OWNER), 4);
    assert_eq!(fence_count(&completed, BUILDER), 4);
    assert_eq!(stock(&completed, OWNER, "food"), 0);
    assert_eq!(stock(&completed, OWNER, "wood"), 0);
    assert_eq!(
        stock(&completed, BUILDER, "food"),
        stock(&offer, BUILDER, "food") + 1
    );
    assert_eq!(
        stock(&completed, CARD_RECIPIENT, "food"),
        stock(&offer, CARD_RECIPIENT, "food")
    );
    equal(
        &completed["players"][OWNER]["workers"],
        &offer["players"][OWNER]["workers"],
        "a Helper fence must not place another person",
    );
    assert!(!offered(&completed, HELPER));
    let helper_body = fence_body(&completed, OWNER);
    assert_eq!(helper_body["farm"]["plan"], helper_plan["plan"]);
    assert_eq!(helper_body["farm"]["cost"], json!({"wood":4}));
    assert_eq!(helper_body["farm"]["result"]["before"]["fences"], json!([]));
    assert_eq!(
        helper_body["farm"]["result"]["after"]["fences"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    equal(
        &helper_body["operation"]["parent_event_id"],
        &helper_action,
        "the Helper fence must belong to its own accepted farm grant",
    );
    assert_eq!(
        completed["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(
                |event| event["boundary"].is_null() && event["result"]["type"] == "player_transfer"
            )
            .count(),
        1
    );
    assert!(
        completed["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(HELPER))
    );
    assert!(
        completed["cards"]["owned"]
            .as_array()
            .unwrap()
            .iter()
            .all(|cards| !cards.as_array().unwrap().contains(&json!(MINI_PASTURE)))
    );
    let received_card = observe(&mut game, CARD_RECIPIENT);
    assert_eq!(
        received_card["cards"]["hand"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|card| **card == MINI_PASTURE)
            .count(),
        1
    );
    assert_eq!(
        received_card["cards"]["hand_counts"][CARD_RECIPIENT]
            .as_u64()
            .unwrap(),
        before_card["cards"]["hand_counts"][CARD_RECIPIENT]
            .as_u64()
            .unwrap()
            + 1
    );
    assert_eq!(
        completed["cards"]["hand_counts"][BUILDER].as_u64().unwrap(),
        before_card["cards"]["hand_counts"][BUILDER]
            .as_u64()
            .unwrap()
            - 1
    );
    let parent_completions: Vec<_> = completed["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "card_after"
                && event["actor"] == BUILDER
                && event["card"]["card"] == MINI_PASTURE
        })
        .collect();
    assert_eq!(parent_completions.len(), 1);
    assert_eq!(parent_completions[0]["card"]["payment"], json!({"food":2}));
    assert_eq!(
        parent_completions[0]["card"]["result"]["passed_to"],
        CARD_RECIPIENT
    );
    equal(
        &parent_completions[0]["operation"]["event_id"],
        &mini_activation["activation"]["event_id"],
        "the resumed Mini Pasture parent must finish its original card activation",
    );
    assert_eq!(completed["current_player"], CARD_RECIPIENT);
    let completed_state = checkpoint(&mut game);
    let table = &completed_state["state"]["card_table"];
    assert_eq!(mini_circulation_count(table), 1);
    assert!(
        !table["activations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["card"] == MINI_PASTURE)
    );
    let history: Vec<_> = table["play_history"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["card"] == MINI_PASTURE)
        .collect();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["owner"], BUILDER);
    equal(
        &history[0]["event_id"],
        &mini_activation["activation"]["event_id"],
        "passing must retain the builder's original physical play history",
    );
    assert_replay(&mut game);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "helper-last-real-fence-undo",
    );
    let undone = observe(&mut game, OWNER);
    assert_eq!(fence_count(&undone, OWNER), 0);
    assert_eq!(fence_count(&undone, BUILDER), 4);
    assert_eq!(stock(&undone, OWNER, "food"), 1);
    assert_eq!(stock(&undone, OWNER, "wood"), 4);
    assert!(
        undone["cards"]["owned"][BUILDER]
            .as_array()
            .unwrap()
            .contains(&json!(MINI_PASTURE))
    );
    assert!(
        !observe(&mut game, CARD_RECIPIENT)["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(MINI_PASTURE))
    );
    assert_eq!(
        undone["cards"]["hand_counts"][CARD_RECIPIENT],
        before_card["cards"]["hand_counts"][CARD_RECIPIENT]
    );
    let undone_state = serde_json::to_value(recovered_core(&game)).unwrap();
    assert_eq!(
        mini_circulation_count(&undone_state["state"]["card_table"]),
        1
    );
    let restored_activation = undone_state["state"]["card_table"]["activations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["card"] == MINI_PASTURE)
        .unwrap();
    equal(
        restored_activation,
        &mini_activation,
        "last Fence Undo must restore the suspended parent's exact active Mini Pasture",
    );
}
