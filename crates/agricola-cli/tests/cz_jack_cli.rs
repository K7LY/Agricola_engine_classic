#[allow(dead_code)]
mod support;

use agricola_core::Command;
use agricola_core::cards::{self, CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use std::time::Instant;
use support::Game;

const OWNER: usize = 0;
const JACK: &str = "107003";
const WOODCUTTER: &str = "101176";
const FILLER: &[&str] = &[
    "grain_seeds",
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
    let reply = game.request(json!({"id":"jack-observe","method":"observe","player":viewer}));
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
            "Jack route timed out before {goal}"
        );
        assert!(
            game.observation["round"].as_u64().unwrap() <= 2,
            "Jack route passed round2"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("Jack route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("Jack route exceeded its command bound before {goal}");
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
    let path = game.save.with_file_name("jack-public-record.json");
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
            core.apply_bot(&format!("jack-public-replay-{next_id}"), Command::Advance)
                .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("jack-public-replay-{next_id}"), command)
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

fn owned(view: &Value, player: usize, card: &str) -> bool {
    view["cards"]["owned"][player]
        .as_array()
        .unwrap()
        .iter()
        .any(|id| id == card)
}
fn borrowed(view: &Value) -> Option<Value> {
    view["legal_actions"]
        .as_array()?
        .iter()
        .find(|command| {
            command["type"] == "choose_effect_option"
                && command["option"]["kind"] == "borrow_occupation"
                && command["option"]["owner"] == 2
                && command["option"]["card"] == WOODCUTTER
        })
        .cloned()
}
fn harmless_occupation(card: CardId) -> bool {
    cards::card(card).is_ok_and(|definition| {
        definition.kind == cards::CardKind::Occupation
            && card != CardId::JackOfAllTrades
            && matches!(definition.cost, cards::CardCost::OccupationActionFee)
            && definition.prerequisite == cards::Prerequisite::None
            && definition.additional_play_cost.is_empty()
            && definition.self_before_payment_receipt.is_empty()
            && cards::on_play(card, 5).is_ok_and(|effects| effects.is_empty())
    })
}
#[test]
fn jack_normal_e_cz_paid_borrow_expiry_next_occupation_discard_replay_and_last_undo() {
    let seed = 72;
    let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::Cz])
        .unwrap()
        .initial_setup_snapshot()
        .unwrap();
    assert_eq!(CardId::Woodcutter.to_string(), WOODCUTTER);
    assert!(setup.hands[0].contains(&CardId::JackOfAllTrades));
    assert!(setup.hands[2].contains(&CardId::Woodcutter));
    let next = setup.hands[0]
        .iter()
        .copied()
        .find(|&card| harmless_occupation(card))
        .expect("normal dealt Jack hand has an ordinary occupation without a play effect");
    let next = next.to_string();
    let private: Vec<_> = setup.hands[0]
        .iter()
        .map(ToString::to_string)
        .filter(|card| card != JACK && card != &next)
        .collect();
    let mut game = Game::new_with_decks(seed, "e,cz");
    place(&mut game, 0, 0, "occupation", "jack-place-first");
    play(&mut game, 0, JACK, json!({}), "jack-first");
    assert_eq!(stock(&game.observation, 0, "food"), 2);
    assert!(owned(&game.observation, 0, JACK));
    let jack_body = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["stage"] == "card_body" && event["card"]["card"] == JACK)
        .unwrap();
    let jack_activation = jack_body["operation"]["event_id"].clone();
    place(&mut game, 1, 0, "day_laborer", "jack-player1");
    finish(&mut game);
    place(
        &mut game,
        2,
        0,
        "p5_occupation_or_family_growth",
        "jack-woodcutter-place",
    );
    play(
        &mut game,
        2,
        WOODCUTTER,
        json!({"food":1}),
        "jack-woodcutter",
    );
    assert_eq!(stock(&game.observation, 2, "food"), 2);
    for (player, space) in [(3, "grain_seeds"), (4, "fishing")] {
        place(&mut game, player, 0, space, &format!("jack-player{player}"));
        finish(&mut game);
    }
    assert_eq!(game.observation["current_player"], 0);
    let foreign_hands: Vec<_> = (1..5)
        .map(|viewer| observe(&mut game, viewer)["cards"]["hand"].clone())
        .collect();
    place(&mut game, 0, 1, "forest", "jack-real-forest");
    drive_until(&mut game, "actual Woodcutter borrowing offer", |view| {
        borrowed(view).is_some()
    });
    let choice = borrowed(&game.observation).unwrap();
    let before = checkpoint(&mut game);
    assert!(lease(&before).is_null());
    assert_eq!(stock(&game.observation, 0, "food"), 2);
    let mut self_borrow = choice.clone();
    self_borrow["option"] = json!({"kind":"borrow_occupation","owner":0,"card":JACK});
    reject(&mut game, "jack-cannot-copy-self", self_borrow);
    let mut wrong_actor = choice.clone();
    wrong_actor["player"] = json!(1);
    reject(&mut game, "jack-wrong-borrower", wrong_actor);
    apply_cli(
        &mut game,
        0,
        &[
            "choose-effect-option",
            "--player",
            "0",
            "--key",
            &choice["key"].to_string(),
            "--option",
            &choice["option"].to_string(),
            "--id",
            "jack-borrow-choice",
        ],
    );
    let selected = checkpoint(&mut game);
    assert!(lease(&selected).is_null());
    assert_eq!(
        stock(&game.observation, 0, "food"),
        2,
        "selection must not pay the borrow cost"
    );
    drive_until(&mut game, "actual Jack payment Before", |view| {
        view["lifecycle"]["subject"]["type"] == "ability_payment"
            && view["lifecycle"]["subject"]["goods"] == json!({"food":1})
            && view["lifecycle"]["boundary"] == "before"
    });
    let payment_before = observe(&mut game, 0);
    let subject = payment_before["lifecycle"]["subject"].clone();
    equal(
        &subject["source"]["key"],
        &choice["key"],
        "borrowing payment lost the selected source key",
    );
    assert_eq!(subject["source"]["source"]["kind"], "physical");
    assert_eq!(subject["source"]["source"]["source"]["card"], JACK);
    assert_eq!(
        subject["source"]["source"]["source"]["activation_event_id"],
        jack_activation
    );
    checkpoint(&mut game);
    apply_cli(&mut game, 0, &["advance", "--id", "jack-borrow-before"]);
    let payment_body = observe(&mut game, 0);
    assert!(payment_body["lifecycle"]["boundary"].is_null());
    equal(
        &payment_body["lifecycle"]["subject"],
        &subject,
        "borrow payment changed its source",
    );
    assert_eq!(stock(&payment_body, 0, "food"), 2);
    checkpoint(&mut game);
    apply_cli(&mut game, 0, &["advance", "--id", "jack-borrow-body"]);
    let paid = observe(&mut game, 0);
    assert_eq!(paid["lifecycle"]["boundary"], "after");
    assert_eq!(stock(&paid, 0, "food"), 1);
    assert_eq!(
        stock(&paid, 2, "food"),
        2,
        "borrowing food must go to supply"
    );
    let paid_snapshot = checkpoint(&mut game);
    let active = lease(&paid_snapshot);
    assert!(!active.is_null());
    assert_eq!(active["source"]["jack"]["card"], JACK);
    assert_eq!(active["source"]["jack"]["owner"], 0);
    assert_eq!(
        active["source"]["jack"]["activation_event_id"],
        jack_activation
    );
    assert_eq!(active["source"]["copied"]["card"], WOODCUTTER);
    assert_eq!(active["source"]["copied"]["owner"], 2);
    assert_eq!(
        active["source"]["event_id"],
        payment_body["lifecycle"]["operation"]["event_id"]
    );
    for viewer in 0..5 {
        let view = observe(&mut game, viewer);
        equal(
            &view["cards"]["occupation_lease"],
            active,
            "public copied occupation changed across viewers",
        );
        assert!(owned(&view, 0, JACK));
        assert!(!owned(&view, 0, WOODCUTTER));
        assert!(owned(&view, 2, WOODCUTTER));
    }
    finish(&mut game);
    let complete = observe(&mut game, 0);
    assert_eq!(stock(&complete, 0, "wood"), 4);
    assert_eq!(stock(&complete, 2, "wood"), 0);
    let complete_snapshot = checkpoint(&mut game);
    assert!(
        lease(&complete_snapshot).is_null(),
        "actual turn end must close the lease"
    );
    assert!(complete["cards"]["occupation_lease"].is_null());
    let usage: Vec<_> = complete_snapshot["state"]["source_ability_uses"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|usage| {
            usage["use_key"] == json!({"kind":"physical","activation_event_id":jack_activation})
        })
        .collect();
    assert_eq!(usage.len(), 1);
    assert_eq!(usage[0]["count"], 1);
    assert_eq!(usage[0]["last_round"], 1);
    let payments: Vec<_> = complete_snapshot["state"]["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "occupation_lease"
        })
        .collect();
    assert_eq!(payments.len(), 1);
    equal(
        &payments[0]["result"]["lease"],
        active,
        "successful borrowing result changed its actual lease",
    );
    assert_eq!(payments[0]["result"]["cost"], json!({"food":1}));
    for viewer in 1..5 {
        let view = observe(&mut game, viewer);
        equal(
            &view["cards"]["hand"],
            &foreign_hands[viewer - 1],
            "borrow changed a foreign hand",
        );
        for card in &private {
            assert!(
                !view.to_string().contains(card),
                "borrow exposed an unplayed private card"
            );
        }
    }
    reject(&mut game, "jack-expired-old-choice", choice);
    drive_until(&mut game, "round2 owner turn", |view| {
        view["round"] == 2 && view["phase"] == "work" && view["current_player"] == 0 && stable(view)
    });
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(0, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    place(&mut game, 0, 0, "occupation", "jack-next-occupation-place");
    at_stage(&mut game, "action_choice");
    apply_cli(
        &mut game,
        0,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            &next,
            "--id",
            "jack-next-choose",
        ],
    );
    assert!(
        owned(&game.observation, 0, JACK),
        "preparation discarded Jack"
    );
    at_stage(&mut game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    apply_cli(&mut game, 0, &["advance", "--id", "jack-next-payment"]);
    assert_eq!(stock(&game.observation, 0, "food"), 0);
    assert!(
        owned(&game.observation, 0, JACK),
        "payment discarded Jack before the play succeeded"
    );
    at_stage(&mut game, "card_body");
    checkpoint(&mut game);
    apply_cli(&mut game, 0, &["advance", "--id", "jack-next-body"]);
    assert!(!owned(&game.observation, 0, JACK));
    assert!(owned(&game.observation, 0, &next));
    finish(&mut game);
    let final_snapshot = checkpoint(&mut game);
    assert!(lease(&final_snapshot).is_null());
    let record = assert_replay(&mut game);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["command"]["type"] == "choose_effect_option"
                && entry["command"]["option"]["kind"] == "borrow_occupation")
            .count(),
        1
    );
    assert_eq!(game.observation["undo_available_for"], 0);
    apply_cli(
        &mut game,
        0,
        &[
            "undo",
            "--player",
            "0",
            "--id",
            "jack-last-next-occupation-undo",
        ],
    );
    let undone = checkpoint(&mut game);
    equal(
        &undone["state"],
        &before_last["state"],
        "last Undo changed the full pre-occupation state",
    );
    equal(
        &game.cli_for(0, &["record"]),
        &before_record,
        "last Undo changed the preceding complete record",
    );
    for (viewer, expected) in before_views.iter().enumerate() {
        equal(
            &without_undo_ui(observe(&mut game, viewer)),
            expected,
            "last Undo changed a complete viewer observation",
        );
    }
    assert!(owned(&game.observation, 0, JACK));
    assert_eq!(
        stock(&game.observation, 0, "wood"),
        4,
        "last Undo erased the earlier copied receipt"
    );
}
