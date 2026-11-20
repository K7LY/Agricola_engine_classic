#[allow(dead_code)]
mod support;

use agricola_core::Command;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::Game;

const OWNER: usize = 0;
const ACREAGE: &str = "101105";
const TURNIP: &str = "101137";
const GREENGROCER: &str = "101168";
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
        game.request(json!({"id":"k-card-fields-observe","method":"observe","player":viewer}));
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
    for _ in 0..5000 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(
            game.observation["round"].as_u64().unwrap() <= 5,
            "K card field route passed round5 before {goal}"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("K card field route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("K card field route exceeded its command bound before {goal}");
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
    let path = game.save.with_file_name("k-card-fields-public-record.json");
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
                &format!("k-card-fields-public-replay-{next_id}"),
                Command::Advance,
            )
            .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("k-card-fields-public-replay-{next_id}"), command)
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

fn prerequisite_occupation(card: CardId) -> bool {
    agricola_core::cards::card(card).is_ok_and(|definition| {
        definition.kind == agricola_core::cards::CardKind::Occupation
            && definition.cost == agricola_core::cards::CardCost::OccupationActionFee
            && definition.additional_play_cost.is_empty()
            && definition.self_before_payment_receipt.is_empty()
            && definition.prerequisite == agricola_core::cards::Prerequisite::None
            && definition.abilities.is_empty()
            && definition
                .modifiers
                .iter()
                .all(|modifier| matches!(modifier, agricola_core::cards::Modifier::EndScore { .. }))
            && agricola_core::cards::on_play(card, 1).is_ok_and(|effects| effects.is_empty())
    })
}

fn normal_deal() -> (Game, [String; 2]) {
    let required: Vec<CardId> = [ACREAGE, TURNIP, GREENGROCER]
        .into_iter()
        .map(|id| id.parse().unwrap())
        .collect();
    let (seed, occupations) = (0..262144).find_map(|seed| {
        let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::K])
            .unwrap().initial_setup_snapshot().unwrap();
        if !required.iter().all(|card| setup.hands[OWNER].contains(card)) {
            return None;
        }
        let occupations: Vec<_> = setup.hands[OWNER].iter().copied()
            .filter(|card| !required.contains(card) && prerequisite_occupation(*card)).take(2).collect();
        (occupations.len() == 2).then(|| (seed,
            [serde_json::to_value(occupations[0]).unwrap().as_str().unwrap().to_owned(),
             serde_json::to_value(occupations[1]).unwrap().as_str().unwrap().to_owned()]))
    }).expect("bounded natural E/K deal with both K fields, Greengrocer and two ordinary prerequisites");
    (
        Game::new_with_decks_and_starting_player(seed, "e,k", OWNER),
        occupations,
    )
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

fn occupation_count(view: &Value) -> usize {
    view["cards"]["owned"][OWNER]
        .as_array()
        .unwrap()
        .iter()
        .filter(|id| {
            agricola_core::cards::metadata(id.as_str().unwrap().parse().unwrap()).kind
                == agricola_core::cards::CardKind::Occupation
        })
        .count()
}

fn grain_and_vegetable(game: &mut Game, round: u8, worker: usize, label: &str) {
    turn(game, OWNER, round, worker);
    let before = observe(game, OWNER);
    place(game, OWNER, worker, "grain_seeds", label);
    finish(game);
    let after = observe(game, OWNER);
    assert_eq!(
        stock(&after, OWNER, "grain"),
        stock(&before, OWNER, "grain") + 1
    );
    assert_eq!(
        stock(&after, OWNER, "vegetable"),
        stock(&before, OWNER, "vegetable") + 1
    );
}

fn activation(snapshot: &Value, card: &str) -> Value {
    snapshot["state"]["card_table"]["activations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["card"] == card)
        .unwrap()["activation"]["event_id"]
        .clone()
}

#[test]
fn k_card_fields_natural_paid_prerequisites_turnip_whole_sow_slots_sources_and_strict_replay_before_last_undo()
 {
    let (mut game, prerequisites) = normal_deal();
    turn(&mut game, OWNER, 1, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        "k-fields-greengrocer-real-place",
    );
    commit_card(
        &mut game,
        GREENGROCER,
        json!({"food":1}),
        "k-fields-greengrocer-paid",
    );
    finish(&mut game);
    grain_and_vegetable(&mut game, 1, 1, "k-fields-first-real-seeds");

    turn(&mut game, OWNER, 2, 0);
    place(
        &mut game,
        OWNER,
        0,
        "occupation",
        "k-fields-second-occupation-real-place",
    );
    commit_card(
        &mut game,
        &prerequisites[0],
        json!({"food":1}),
        "k-fields-second-occupation-paid",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 2, 1);
    assert_eq!(occupation_count(&game.observation), 2);
    place(
        &mut game,
        OWNER,
        1,
        "starting_player",
        "k-fields-acreage-real-opportunity",
    );
    commit_card(&mut game, ACREAGE, json!({}), "k-fields-acreage-no-cost");
    finish(&mut game);
    let acreage_played = observe(&mut game, OWNER);
    assert!(
        acreage_played["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(ACREAGE))
    );
    assert!(
        acreage_played["players"][OWNER]["card_crops"]["stacks"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    let acreage_activation = activation(&checkpoint(&mut game), ACREAGE);

    turn(&mut game, OWNER, 3, 0);
    place(
        &mut game,
        OWNER,
        0,
        "day_laborer",
        "k-fields-real-occupation-food",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 3, 1);
    place(
        &mut game,
        OWNER,
        1,
        "occupation",
        "k-fields-third-occupation-real-place",
    );
    commit_card(
        &mut game,
        &prerequisites[1],
        json!({"food":1}),
        "k-fields-third-occupation-paid",
    );
    finish(&mut game);
    assert_eq!(occupation_count(&observe(&mut game, OWNER)), 3);

    grain_and_vegetable(&mut game, 4, 0, "k-fields-second-real-seeds");
    turn(&mut game, OWNER, 4, 1);
    place(
        &mut game,
        OWNER,
        1,
        "plow_field",
        "k-fields-real-physical-plow",
    );
    at_stage(&mut game, "action_choice");
    let plow = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_farm"
                && command["plan"]["type"] == "plow"
                && command["plan"]["cells"]
                    .as_array()
                    .is_some_and(|cells| cells.len() == 1)
        })
        .expect("the ordinary Plow 1 Field action offers a physical cell")
        .clone();
    let physical_cell = plow["plan"]["cells"][0].clone();
    retry_command(&mut game, "k-fields-physical-plow-choice", plow);
    at_stage(&mut game, "farm_body");
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "k-fields-physical-plow-body"],
    );
    finish(&mut game);

    grain_and_vegetable(&mut game, 5, 0, "k-fields-third-real-seeds");
    turn(&mut game, OWNER, 5, 1);
    let before = observe(&mut game, OWNER);
    assert_eq!(occupation_count(&before), 3);
    assert!(stock(&before, OWNER, "grain") >= 3 && stock(&before, OWNER, "vegetable") >= 1);
    let fields: Vec<_> = before["players"][OWNER]["farm"]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|cell| cell["kind"] == "field")
        .collect();
    assert_eq!(fields.len(), 1);
    assert!(fields[0]["stacks"].as_array().unwrap().is_empty());
    assert!(
        before["players"][OWNER]["card_crops"]["stacks"]
            .as_object()
            .unwrap()
            .is_empty()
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
        "starting_player",
        "k-fields-turnip-real-opportunity",
    );
    commit_card(&mut game, TURNIP, json!({}), "k-fields-turnip-no-cost");
    assert_eq!(
        game.observation["lifecycle"]["operation"]["target"],
        "card-play"
    );
    checkpoint(&mut game);
    drive_until(
        &mut game,
        "Turnip Field's optional whole-farm sowing child",
        |view| {
            view["pending"]["space"] == "farm_grant"
                && view["pending"]["next_stage"] == "action_choice"
                && view["lifecycle"].is_null()
        },
    );
    let offered = observe(&mut game, OWNER);
    assert!(
        offered["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["type"] == "finish_action")
    );
    let active = checkpoint(&mut game);
    let turnip_activation = activation(&active, TURNIP);
    equal(
        &activation(&active, ACREAGE),
        &acreage_activation,
        "the old Acreage activation must survive the later Turnip play",
    );
    let plan = json!({"type":"sow","plantings":[
        {"site":{"kind":"farm_cell","cell":physical_cell},"crop":"grain"},
        {"site":{"kind":"card","card":ACREAGE,"slot":0},"crop":"grain"},
        {"site":{"kind":"card","card":ACREAGE,"slot":1},"crop":"grain"},
        {"site":{"kind":"card","card":TURNIP,"slot":0},"crop":"vegetable"}
    ]});
    let sow = offered["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["type"] == "choose_farm" && command["plan"] == plan)
        .expect("Turnip must advertise the complete mixed physical and card-field Sow plan")
        .clone();
    reject(
        &mut game,
        "k-fields-repeat-owned-turnip-rejected",
        json!({"type":"choose_card","player":OWNER,"card":TURNIP,"cost":{"kind":"resources"}}),
    );
    let mut duplicate = sow.clone();
    duplicate["plan"]["plantings"][2]["site"] = duplicate["plan"]["plantings"][1]["site"].clone();
    reject(
        &mut game,
        "k-fields-duplicate-card-slot-rejected",
        duplicate,
    );
    let mut outside_capacity = sow.clone();
    outside_capacity["plan"]["plantings"][2]["site"]["slot"] = json!(2);
    reject(
        &mut game,
        "k-fields-acreage-third-slot-rejected",
        outside_capacity,
    );
    retry_command(&mut game, "k-fields-actual-mixed-sow-choice", sow);
    at_stage(&mut game, "farm_body");
    let before_sow = observe(&mut game, OWNER);
    assert_eq!(
        stock(&before_sow, OWNER, "grain"),
        stock(&before, OWNER, "grain")
    );
    assert_eq!(
        stock(&before_sow, OWNER, "vegetable"),
        stock(&before, OWNER, "vegetable")
    );
    assert!(
        before_sow["players"][OWNER]["card_crops"]["stacks"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "k-fields-actual-mixed-sow-body"],
    );
    finish(&mut game);
    let completed = observe(&mut game, OWNER);
    assert_eq!(
        stock(&completed, OWNER, "grain"),
        stock(&before, OWNER, "grain") - 3
    );
    assert_eq!(
        stock(&completed, OWNER, "vegetable"),
        stock(&before, OWNER, "vegetable") - 1
    );
    let bodies: Vec<_> = completed["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == OWNER
                && event["stage"] == "farm_body"
                && event["farm"]["plan"] == plan
        })
        .collect();
    assert_eq!(bodies.len(), 1);
    let body = bodies[0];
    assert_eq!(body["operation"]["target"], "crop-sow");
    assert_eq!(body["farm"]["cost"], json!({"grain":3,"vegetable":1}));
    assert!(
        !completed["trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["operation"]["target"] == "goods-pay"
                && event["operation"]["parent_event_id"] == body["operation"]["event_id"])
    );
    let acreage_source = json!({"kind":"physical","source":{"card":ACREAGE,"owner":OWNER,"activation_event_id":acreage_activation}});
    let turnip_source = json!({"kind":"physical","source":{"card":TURNIP,"owner":OWNER,"activation_event_id":turnip_activation}});
    assert_eq!(
        body["farm"]["sow_sources"],
        json!([
            {"source":acreage_source},{"source":acreage_source},{"source":turnip_source}
        ])
    );
    let card_crops = &completed["players"][OWNER]["card_crops"]["stacks"];
    assert_eq!(card_crops[ACREAGE].as_object().unwrap().len(), 2);
    assert_eq!(card_crops[TURNIP].as_object().unwrap().len(), 1);
    let mut card_stack_ids = Vec::new();
    for slot in ["0", "1"] {
        let stack = &card_crops[ACREAGE][slot];
        assert_eq!(stack["crop"], "grain");
        assert_eq!(stack["count"], 3);
        equal(
            &stack["source"],
            &acreage_source,
            "each Acreage slot must retain its physical source",
        );
        card_stack_ids.push(stack["id"].as_u64().unwrap());
    }
    let turnip_stack = &card_crops[TURNIP]["0"];
    assert_eq!(turnip_stack["crop"], "vegetable");
    assert_eq!(turnip_stack["count"], 2);
    equal(
        &turnip_stack["source"],
        &turnip_source,
        "the Turnip slot must retain its new physical source",
    );
    card_stack_ids.push(turnip_stack["id"].as_u64().unwrap());
    card_stack_ids.sort_unstable();
    card_stack_ids.dedup();
    assert_eq!(card_stack_ids.len(), 3);
    let physical =
        &completed["players"][OWNER]["farm"]["cells"][physical_cell.as_u64().unwrap() as usize];
    assert_eq!(physical["stacks"].as_array().unwrap().len(), 1);
    assert_eq!(physical["stacks"][0]["crop"], "grain");
    assert_eq!(physical["stacks"][0]["count"], 3);
    assert_eq!(
        completed["players"][OWNER]["farm"]["cells"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|cell| cell["kind"] == "field")
            .count(),
        1
    );
    let result_stacks = body["farm"]["result"]["sow"]["stacks"].as_array().unwrap();
    assert_eq!(result_stacks.len(), 4);
    assert_eq!(
        result_stacks
            .iter()
            .filter(|source| source["kind"] == "farm" && source["cell"] == physical_cell)
            .count(),
        1
    );
    assert_eq!(
        result_stacks
            .iter()
            .filter(|source| source["kind"] == "card"
                && source["card"] == ACREAGE
                && source["activation_event_id"] == acreage_activation)
            .count(),
        2
    );
    assert_eq!(
        result_stacks
            .iter()
            .filter(|source| source["kind"] == "card"
                && source["card"] == TURNIP
                && source["activation_event_id"] == turnip_activation)
            .count(),
        1
    );
    let before_duplicate = fs::read(&game.save).unwrap();
    retry_command(
        &mut game,
        "k-fields-turnip-no-cost-body",
        json!({"type":"advance"}),
    );
    assert_eq!(fs::read(&game.save).unwrap(), before_duplicate);
    equal(
        &observe(&mut game, OWNER),
        &completed,
        "late accepted Turnip Body retry must not sow or grant twice",
    );
    for card in [ACREAGE, TURNIP] {
        assert_eq!(
            completed["cards"]["owned"][OWNER]
                .as_array()
                .unwrap()
                .iter()
                .filter(|owned| **owned == card)
                .count(),
            1
        );
        assert_eq!(
            completed["trace"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|event| event["actor"] == OWNER
                    && event["stage"] == "card_body"
                    && event["card"]["card"] == card)
                .count(),
            1
        );
    }
    checkpoint(&mut game);
    assert_replay(&mut game);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "k-fields-last-real-turnip-and-sow-undo",
    );
    let undone = observe(&mut game, OWNER);
    assert!(
        undone["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(ACREAGE))
    );
    assert!(
        !undone["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(TURNIP))
    );
    assert!(
        undone["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(TURNIP))
    );
    assert!(
        undone["players"][OWNER]["card_crops"]["stacks"]
            .as_object()
            .unwrap()
            .is_empty()
    );
}
