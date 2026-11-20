#[allow(dead_code)]
mod support;

use agricola_core::Command;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use std::time::Instant;
use support::Game;

const OWNER: usize = 0;
const JACK: &str = "107003";
const ROBBER: &str = "107011";
const PHYSICAL_OWNER: usize = 2;
const FILLER: &[&str] = &[
    "grain_seeds",
    "forest",
    "day_laborer",
    "clay_pit",
    "fishing",
    "p5_reed_stone_wood",
    "p5_clay_3",
    "p5_wood_4",
    "reed_bank",
    "plow_field",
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
        game.request(json!({"id":"borrowed-robber-observe","method":"observe","player":viewer}));
    assert_eq!(reply["ok"], true);
    reply["result"].clone()
}
fn equal(left: &Value, right: &Value, context: &str) {
    assert!(left == right, "{context}");
}
fn next_command(view: &Value) -> Option<Value> {
    let actions = view["legal_actions"].as_array()?;
    ["advance","finish_timing","finish_action"].iter()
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
    let started = Instant::now();
    for _ in 0..1600 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(
            started.elapsed().as_secs() < 300,
            "Borrowed Robber route timed out before {goal}"
        );
        assert!(
            game.observation["round"].as_u64().unwrap() <= 2,
            "Borrowed Robber route passed round2"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("Borrowed Robber route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("Borrowed Robber route exceeded its command bound before {goal}");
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
fn play(game: &mut Game, player: usize, card: &str, payment: Value, label: &str) {
    at_stage(game, "action_choice");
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
            &format!("{label}-choose"),
        ],
    );
    if payment.as_object().unwrap().is_empty() {
        at_stage(game, "card_body");
        equal(
            &game.observation["pending"]["card"]["payment"],
            &payment,
            "free occupation acquired a payment",
        );
    } else {
        at_stage(game, "card_payment_body");
        equal(
            &game.observation["pending"]["card"]["payment"],
            &payment,
            "ordinary occupation fee changed",
        );
        apply_cli(
            game,
            player,
            &["advance", "--id", &format!("{label}-payment")],
        );
        at_stage(game, "card_body");
    }
    apply_cli(game, player, &["advance", "--id", &format!("{label}-body")]);
    finish(game);
}
fn lease(snapshot: &Value) -> &Value {
    &snapshot["state"]["card_table"]["occupation_lease"]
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
        .with_file_name("borrowed-robber-public-record.json");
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
                &format!("borrowed-robber-public-replay-{next_id}"),
                Command::Advance,
            )
            .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("borrowed-robber-public-replay-{next_id}"), command)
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

fn owns(view: &Value, player: usize, card: &str) -> bool {
    view["cards"]["owned"][player]
        .as_array()
        .unwrap()
        .contains(&json!(card))
}

fn normal_deal() -> Game {
    let seed = (0..512)
        .find(|&seed| {
            let setup =
                agricola_core::Game::with_decks(seed, PHYSICAL_OWNER, vec![Deck::E, Deck::Cz])
                    .unwrap()
                    .initial_setup_snapshot()
                    .unwrap();
            setup.hands[PHYSICAL_OWNER].contains(&CardId::Robber)
                && setup.hands[OWNER].contains(&CardId::JackOfAllTrades)
        })
        .expect("bounded natural E+Cz deal containing separate Robber and Jack owners");
    Game::new_with_decks_and_starting_player(seed, "e,cz", PHYSICAL_OWNER)
}

fn borrowing_option(view: &Value) -> Option<Value> {
    view["legal_actions"]
        .as_array()?
        .iter()
        .find(|command| {
            command["type"] == "choose_effect_option"
                && command["option"]["kind"] == "borrow_occupation"
                && command["option"]["owner"] == PHYSICAL_OWNER
                && command["option"]["card"] == ROBBER
        })
        .cloned()
}

fn settle_skip(game: &mut Game, before: &Value, command: &Value) -> Value {
    let first = before["lifecycle_trace"].as_array().unwrap().len();
    let good = command["good"].as_str().unwrap();
    for _ in 0..100 {
        let own = observe(game, OWNER);
        equal(
            &own["spaces"],
            &before["spaces"],
            "borrowed skip changed board spaces",
        );
        equal(
            &own["trace"],
            &before["trace"],
            "borrowed skip fabricated an action or placement",
        );
        for player in 0..5 {
            equal(
                &own["players"][player]["workers"],
                &before["players"][player]["workers"],
                "borrowed skip changed a person's placement",
            );
            if player != OWNER {
                equal(
                    &own["players"][player]["inventory"],
                    &before["players"][player]["inventory"],
                    "borrowed reward changed another player's inventory",
                );
            }
        }
        let events = &own["lifecycle_trace"].as_array().unwrap()[first..];
        let received = events.iter().any(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "work_turn_skip_receipt"
        });
        if !received {
            assert_eq!(stock(&own, OWNER, good), stock(before, OWNER, good));
            assert_eq!(own["current_player"], OWNER);
        }
        if stable(&own) {
            assert_eq!(own["current_player"], 1);
            assert_eq!(stock(&own, OWNER, good), stock(before, OWNER, good) + 1);
            let skips: Vec<_> = events
                .iter()
                .filter(|event| {
                    event["boundary"].is_null() && event["result"]["type"] == "work_turn_skipped"
                })
                .collect();
            assert_eq!(skips.len(), 1);
            equal(
                &skips[0]["result"]["source"],
                &command["source"],
                "skip changed its qualified borrowed source",
            );
            assert_eq!(skips[0]["actor"], OWNER);
            assert_eq!(skips[0]["result"]["good"], good);
            let receipts: Vec<_> = events
                .iter()
                .filter(|event| event["subject"]["type"] == "work_turn_skip_receipt")
                .collect();
            assert_eq!(receipts.len(), 3);
            assert_eq!(receipts[0]["boundary"], "before");
            assert!(receipts[1]["boundary"].is_null());
            assert_eq!(receipts[2]["boundary"], "after");
            let goods = json!({(good): 1});
            for event in &receipts {
                equal(
                    &event["subject"]["source"],
                    &command["source"],
                    "receipt changed its live source",
                );
                equal(
                    &event["subject"]["skip_event_id"],
                    &skips[0]["operation"]["event_id"],
                    "receipt lost its earned skip",
                );
                equal(
                    &event["subject"]["goods"],
                    &goods,
                    "receipt changed the earned reward",
                );
                equal(
                    &event["operation"]["parent_event_id"],
                    &skips[0]["operation"]["event_id"],
                    "receipt lost its skip parent",
                );
            }
            assert_eq!(receipts[1]["result"]["type"], "work_turn_skip_receipt");
            equal(
                &receipts[1]["result"]["source"],
                &command["source"],
                "successful receipt lost its source",
            );
            equal(
                &receipts[1]["result"]["skip_event_id"],
                &skips[0]["operation"]["event_id"],
                "successful receipt lost its skip",
            );
            equal(
                &receipts[1]["result"]["goods"],
                &goods,
                "successful receipt changed its reward",
            );
            assert!(
                own["cards"]["occupation_lease"].is_null(),
                "skipped turn handoff retained the borrowed lease"
            );
            return own;
        }
        if own["lifecycle"]["subject"]["type"] == "work_turn_skip_receipt"
            && own["lifecycle"]["boundary"].is_null()
        {
            checkpoint(game);
            apply_cli(
                game,
                OWNER,
                &["advance", "--id", "borrowed-robber-earned-reward"],
            );
            continue;
        }
        let continuation = next_command(&game.observation)
            .expect("borrowed skip must expose its next normal continuation");
        game.apply(continuation);
        game.restart();
    }
    panic!("borrowed Robber receipt did not finish its real person turn");
}

#[test]
fn borrowed_robber_normal_e_cz_paid_plays_food_wood_strict_replay_then_last_undo() {
    for good in ["food", "wood"] {
        let mut game = normal_deal();
        turn(&mut game, PHYSICAL_OWNER, 1, 0);
        place(
            &mut game,
            PHYSICAL_OWNER,
            0,
            "p5_occupation_or_family_growth",
            "borrowed-robber-owner-place",
        );
        play(
            &mut game,
            PHYSICAL_OWNER,
            ROBBER,
            json!({"food":1}),
            "borrowed-robber-owner",
        );
        assert!(owns(
            &observe(&mut game, PHYSICAL_OWNER),
            PHYSICAL_OWNER,
            ROBBER
        ));
        turn(&mut game, OWNER, 2, 0);
        place(
            &mut game,
            OWNER,
            0,
            "p5_occupation_or_family_growth",
            "borrowed-robber-jack-place",
        );
        play(
            &mut game,
            OWNER,
            JACK,
            json!({"food":1}),
            "borrowed-robber-jack",
        );
        turn(&mut game, OWNER, 2, 1);
        let available = observe(&mut game, OWNER);
        assert!(stable(&available));
        assert!(owns(&available, OWNER, JACK));
        assert!(!owns(&available, OWNER, ROBBER));
        assert_eq!(available["cards"]["owned"][OWNER], json!([JACK]));
        assert!(owns(&available, PHYSICAL_OWNER, ROBBER));
        let choice = borrowing_option(&available)
            .expect("between actions, legal actions must expose the actual target-specific Robber borrow option");
        let before_borrow = checkpoint(&mut game);
        assert!(lease(&before_borrow).is_null());
        let food_before = stock(&available, OWNER, "food");
        let physical_before = available["players"][PHYSICAL_OWNER]["inventory"].clone();
        let mut wrong = choice.clone();
        wrong["player"] = json!(1);
        reject(&mut game, "borrowed-robber-wrong-borrower", wrong);
        apply_cli(
            &mut game,
            OWNER,
            &[
                "choose-effect-option",
                "--player",
                "0",
                "--key",
                &choice["key"].to_string(),
                "--option",
                &choice["option"].to_string(),
                "--id",
                "borrowed-robber-copy-choice",
            ],
        );
        drive_until(&mut game, "real one Food borrow payment Body", |view| {
            view["lifecycle"]["subject"]["type"] == "ability_payment"
                && view["lifecycle"]["subject"]["goods"] == json!({"food":1})
                && view["lifecycle"]["boundary"].is_null()
        });
        assert_eq!(
            stock(&observe(&mut game, OWNER), OWNER, "food"),
            food_before
        );
        checkpoint(&mut game);
        apply_cli(
            &mut game,
            OWNER,
            &["advance", "--id", "borrowed-robber-copy-payment"],
        );
        assert_eq!(
            stock(&observe(&mut game, OWNER), OWNER, "food"),
            food_before - 1
        );
        finish(&mut game);
        let paid = checkpoint(&mut game);
        assert!(!lease(&paid).is_null());
        assert_eq!(lease(&paid)["source"]["copied"]["card"], ROBBER);
        assert_eq!(lease(&paid)["source"]["copied"]["owner"], PHYSICAL_OWNER);
        let before_skip = observe(&mut game, OWNER);
        assert_eq!(before_skip["current_player"], OWNER);
        equal(
            &before_skip["players"][PHYSICAL_OWNER]["inventory"],
            &physical_before,
            "borrowing paid the physical owner instead of the supply",
        );
        let before_state = checkpoint(&mut game);
        let before_record = game.cli_for(OWNER, &["record"]);
        let before_views: Vec<_> = (0..5)
            .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
            .collect();
        let command = before_skip["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|command| command["type"] == "skip_work_turn" && command["good"] == good)
            .expect("a paid borrowed Robber must permit a real person-turn skip")
            .clone();
        assert_eq!(command["source"]["kind"], "borrowed");
        let source = command["source"].to_string();
        apply_cli(
            &mut game,
            OWNER,
            &[
                "skip-work-turn",
                "--player",
                "0",
                "--source",
                &source,
                "--good",
                good,
                "--id",
                "borrowed-robber-real-skip",
            ],
        );
        let after = settle_skip(&mut game, &before_skip, &command);
        assert!(owns(&after, OWNER, JACK));
        assert!(!owns(&after, OWNER, ROBBER));
        assert!(owns(&after, PHYSICAL_OWNER, ROBBER));
        checkpoint(&mut game);
        let record = assert_replay(&mut game);
        let skips: Vec<_> = record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["command"]["type"] == "skip_work_turn")
            .collect();
        assert_eq!(skips.len(), 1);
        equal(
            &skips[0]["command"],
            &json!({"type":"skip_work_turn","player":OWNER,"source_card":ROBBER,"good":good}),
            "public skip decision contains runtime source IDs",
        );
        assert_eq!(after["undo_available_for"], OWNER);
        apply_cli(
            &mut game,
            OWNER,
            &["undo", "--player", "0", "--id", "borrowed-robber-last-undo"],
        );
        let undone = checkpoint(&mut game);
        equal(
            &undone["state"],
            &before_state["state"],
            "last Undo changed the full pre-skip state",
        );
        equal(
            &game.cli_for(OWNER, &["record"]),
            &before_record,
            "last Undo changed the preceding complete record",
        );
        for (viewer, expected) in before_views.iter().enumerate() {
            equal(
                &without_undo_ui(observe(&mut game, viewer)),
                expected,
                "last Undo changed a complete view",
            );
        }
    }
}
