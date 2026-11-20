#[allow(dead_code)]
mod support;

use agricola_core::Command;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::Game;

const OWNER: usize = 0;
const SHEEP_MARKET: &str = "108107";
const WOODCUTTER: &str = "101176";
const FIREPLACE2: &str = "101001";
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
        game.request(json!({"id":"g-conversion-score-observe","method":"observe","player":viewer}));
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
    for _ in 0..5000 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(
            game.observation["round"].as_u64().unwrap() <= 4,
            "G conversion and score route passed round4 before {goal}"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("G conversion and score route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("G conversion and score route exceeded its command bound before {goal}");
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
        .with_file_name("g-conversion-score-public-record.json");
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
                &format!("g-conversion-score-public-replay-{next_id}"),
                Command::Advance,
            )
            .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(
                &format!("g-conversion-score-public-replay-{next_id}"),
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

fn normal_deal(required: &[&str]) -> Game {
    let required: Vec<CardId> = required.iter().map(|id| id.parse().unwrap()).collect();
    let seed = (0..32768)
        .find(|&seed| {
            let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::G])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            required
                .iter()
                .all(|card| setup.hands[OWNER].contains(card))
        })
        .expect("bounded natural E+G deal containing the required cards");
    Game::new_with_decks_and_starting_player(seed, "e,g", OWNER)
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

fn retry_command(game: &mut Game, id: &str, command: Value) {
    let request = json!({"id":id,"method":"apply","viewer":OWNER,"command":command});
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

fn feeding(view: &Value, player: usize) -> bool {
    view["feeding"]["player"] == player
        && view["legal_actions"].as_array().is_some_and(|actions| {
            actions
                .iter()
                .any(|command| command["type"] == "feed" && command["player"] == player)
        })
}

fn conversion(view: &Value, card: &str, recipe: usize) -> Option<Value> {
    view["legal_actions"]
        .as_array()?
        .iter()
        .find(|command| {
            command["type"] == "convert_card"
                && command["card"] == card
                && command["recipe_index"] == recipe
                && command["units"] == 1
        })
        .cloned()
}

fn conversion_body(game: &mut Game, kind: &str) {
    drive_until(game, "the actual conversion Body", |view| {
        view["lifecycle"]["subject"]["type"] == kind && view["lifecycle"]["boundary"].is_null()
    });
}

fn owns(view: &Value, card: &str) -> bool {
    view["cards"]["owned"][OWNER]
        .as_array()
        .unwrap()
        .contains(&json!(card))
}

fn complete_body_result(view: &Value, kind: &str, card: &str) -> Value {
    let matches: Vec<_> = view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == kind
                && (event["result"]["source_card"] == card
                    || event["result"]["source"]["source"]["source"]["card"] == card)
        })
        .collect();
    assert_eq!(matches.len(), 1, "one successful {kind} Body for {card}");
    matches[0].clone()
}

fn buy_fireplace(game: &mut Game, worker: usize, label: &str) {
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["type"] == "place"
                && command["player"] == OWNER
                && command["worker"] == worker
                && command["space"] == "major_or_minor"),
        "Fireplace purchase requires the publicly revealed legal Major or Minor Improvement action"
    );
    place(
        game,
        OWNER,
        worker,
        "major_or_minor",
        &format!("{label}-place"),
    );
    commit_card(game, FIREPLACE2, json!({"clay":2}), label);
    finish(game);
}

#[test]
fn sheep_market_natural_occupation_prerequisite_harvest_exchange_real_cooking_and_strict_replay_before_last_undo()
 {
    let mut game = normal_deal(&[SHEEP_MARKET, WOODCUTTER]);
    turn(&mut game, OWNER, 1, 0);
    place(&mut game, OWNER, 0, "p5_wood_4", "sheep-market-real-wood");
    finish(&mut game);
    turn(&mut game, OWNER, 1, 1);
    place(
        &mut game,
        OWNER,
        1,
        "p5_occupation_or_family_growth",
        "sheep-market-real-paid-occupation",
    );
    commit_card(
        &mut game,
        WOODCUTTER,
        json!({"food":1}),
        "sheep-market-prerequisite-woodcutter",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 2, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_clay_3",
        "sheep-market-fireplace-real-clay",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 2, 1);
    place(
        &mut game,
        OWNER,
        1,
        "starting_player",
        "sheep-market-real-minor-opportunity",
    );
    commit_card(
        &mut game,
        SHEEP_MARKET,
        json!({"wood":1}),
        "sheep-market-ordinary-price",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 3, 0);
    place(
        &mut game,
        OWNER,
        0,
        "grain_seeds",
        "sheep-market-real-held-grain",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 3, 1);
    if game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|command| command["type"] == "place" && command["space"] == "major_or_minor")
    {
        buy_fireplace(&mut game, 1, "sheep-market-ordinary-fireplace-round3");
    } else {
        let command =
            next_command(&game.observation).expect("a real remaining third-round placement");
        assert_eq!(command["type"], "place");
        game.apply(command);
        finish(&mut game);
    }
    turn(&mut game, OWNER, 4, 0);
    if !owns(&game.observation, FIREPLACE2) {
        buy_fireplace(&mut game, 0, "sheep-market-ordinary-fireplace-round4");
    }
    drive_until(
        &mut game,
        "Sheep Market at the first real Harvest Start",
        |view| offered(view, SHEEP_MARKET),
    );
    let before = observe(&mut game, OWNER);
    assert!(owns(&before, WOODCUTTER) && owns(&before, SHEEP_MARKET) && owns(&before, FIREPLACE2));
    assert_eq!(before["round"], 4);
    assert_eq!(before["timing"]["operation"]["target"], "harvest");
    assert_eq!(before["timing"]["boundary"], "start");
    assert_eq!(stock(&before, OWNER, "grain"), 1);
    let key = effect_key(&before, SHEEP_MARKET);
    assert_eq!(key["ability_index"], 0);
    let mut reverse = key.clone();
    reverse["ability_index"] = json!(2);
    retry_command(
        &mut game,
        "sheep-market-grain-to-sheep-choice",
        json!({"type":"choose_effect","player":OWNER,"key":key}),
    );
    conversion_body(&mut game, "ability_conversion");
    assert_eq!(
        game.observation["lifecycle"]["subject"]["input"],
        json!({"grain":1})
    );
    assert_eq!(
        game.observation["lifecycle"]["subject"]["output"],
        json!({"sheep":1})
    );
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "sheep-market-grain-to-sheep-body"],
    );
    drive_until(
        &mut game,
        "ordinary housing permits the actually received sheep to cook",
        |view| conversion(view, FIREPLACE2, 1).is_some(),
    );
    let received = observe(&mut game, OWNER);
    assert!(!received["housing"].is_null());
    assert_eq!(stock(&received, OWNER, "grain"), 0);
    assert_eq!(stock(&received, OWNER, "sheep"), 1);
    assert!(
        !received["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["operation"]["target"] == "harvest-field")
    );
    reject(
        &mut game,
        "sheep-market-shared-round-reverse-rejected",
        json!({"type":"choose_effect","player":OWNER,"key":reverse}),
    );
    let cooking = conversion(&received, FIREPLACE2, 1).unwrap();
    retry_command(
        &mut game,
        "sheep-market-actual-sheep-cooking-choice",
        cooking,
    );
    conversion_body(&mut game, "card_conversion");
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "sheep-market-actual-sheep-cooking-body"],
    );
    drive_until(
        &mut game,
        "ordinary first-owner feeding after exchange and cooking",
        |view| feeding(view, OWNER),
    );
    let cooked = observe(&mut game, OWNER);
    assert_eq!(stock(&cooked, OWNER, "sheep"), 0);
    assert_eq!(
        stock(&cooked, OWNER, "food"),
        stock(&received, OWNER, "food") + 2
    );
    let exchanged = complete_body_result(&cooked, "ability_conversion", SHEEP_MARKET);
    assert_eq!(exchanged["result"]["input"], json!({"grain":1}));
    assert_eq!(exchanged["result"]["output"], json!({"sheep":1}));
    let converted = complete_body_result(&cooked, "card_conversion", FIREPLACE2);
    assert_eq!(converted["result"]["input"], json!({"sheep":1}));
    assert_eq!(converted["result"]["output"], json!({"food":2}));
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    let feed = cooked["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|command| command["type"] == "feed" && command["player"] == OWNER)
        .max_by_key(|command| command["food"].as_u64().unwrap())
        .unwrap()
        .clone();
    retry_command(&mut game, "sheep-market-real-feeding-choice", feed);
    drive_until(&mut game, "the next family's feeding decision", |view| {
        feeding(view, 1)
    });
    checkpoint(&mut game);
    assert_replay(&mut game);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "sheep-market-last-feeding-undo",
    );
}
