#[allow(dead_code)]
mod support;

use agricola_core::Command;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::Game;

const OWNER: usize = 0;
const CARROT: &str = "108012";
const APPRENTICE: &str = "108018";
const BUSINESSWOMAN: &str = "108025";
const WOODCUTTER: &str = "101176";
const FIREPLACE2: &str = "101001";
const FIREPLACE3: &str = "101002";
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
        game.request(json!({"id":"g-action-grants-observe","method":"observe","player":viewer}));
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
            game.observation["round"].as_u64().unwrap() <= 2,
            "G action grant route passed round2 before {goal}"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("G action grant route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("G action grant route exceeded its command bound before {goal}");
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
        .with_file_name("g-action-grants-public-record.json");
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
                &format!("g-action-grants-public-replay-{next_id}"),
                Command::Advance,
            )
            .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("g-action-grants-public-replay-{next_id}"), command)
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
    let seed = (0..4096)
        .find(|&seed| {
            let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::G])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            required
                .iter()
                .all(|card| setup.hands[OWNER].contains(card))
        })
        .expect("bounded natural E+G deal containing the required occupations");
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

fn carrot_stock(view: &Value) -> usize {
    view["cards"]["stocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|stock| stock["owner"] == OWNER && stock["card"] == CARROT)
        .unwrap()["goods"]
        .as_array()
        .unwrap()
        .len()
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

#[test]
fn carrot_farmer_natural_paid_occupation_actual_plow_stock_purchase_and_strict_replay_before_last_undo()
 {
    let mut game = normal_deal(&[CARROT]);
    turn(&mut game, OWNER, 1, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        "carrot-paid-place",
    );
    commit_card(&mut game, CARROT, json!({"food":1}), "carrot-paid");
    finish(&mut game);
    assert_eq!(carrot_stock(&observe(&mut game, OWNER)), 3);
    turn(&mut game, OWNER, 1, 1);
    let before = observe(&mut game, OWNER);
    assert_eq!(stock(&before, OWNER, "food"), 1);
    assert_eq!(stock(&before, OWNER, "vegetable"), 0);
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    place(&mut game, OWNER, 1, "plow_field", "carrot-real-plow");
    at_stage(&mut game, "action_choice");
    let plan = game.observation["legal_actions"]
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
        .expect("real plow_field must offer a physical field")["plan"]
        .clone();
    apply_cli(
        &mut game,
        OWNER,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &plan.to_string(),
            "--id",
            "carrot-plow-choice",
        ],
    );
    at_stage(&mut game, "farm_body");
    apply_cli(&mut game, OWNER, &["advance", "--id", "carrot-plow-body"]);
    drive_until(
        &mut game,
        "Carrot after the real Plow 1 Field use",
        |view| offered(view, CARROT),
    );
    let offer = observe(&mut game, OWNER);
    assert_eq!(carrot_stock(&offer), 3);
    let key = effect_key(&offer, CARROT);
    reject(
        &mut game,
        "carrot-wrong-payment",
        json!({
            "type":"choose_effect_option","player":OWNER,"key":key,
            "option":{"kind":"pay_then_receive","cost":{"food":0},"goods":{"vegetable":1}}
        }),
    );
    apply_cli(
        &mut game,
        OWNER,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &key.to_string(),
            "--id",
            "carrot-buy-choice",
        ],
    );
    drive_until(&mut game, "Carrot Food1 payment Body", |view| {
        view["lifecycle"]["subject"]["type"] == "ability_payment"
            && view["lifecycle"]["boundary"].is_null()
    });
    assert_eq!(
        game.observation["lifecycle"]["subject"]["goods"],
        json!({"food":1})
    );
    checkpoint(&mut game);
    apply_cli(&mut game, OWNER, &["advance", "--id", "carrot-buy-payment"]);
    assert_eq!(stock(&observe(&mut game, OWNER), OWNER, "food"), 0);
    drive_until(&mut game, "Carrot vegetable receipt Body", |view| {
        view["lifecycle"]["subject"]["type"] == "ability_receipt"
            && view["lifecycle"]["boundary"].is_null()
    });
    assert_eq!(
        game.observation["lifecycle"]["subject"]["from"]["kind"],
        "card_stock"
    );
    assert_eq!(
        game.observation["lifecycle"]["subject"]["from"]["card"],
        CARROT
    );
    checkpoint(&mut game);
    apply_cli(&mut game, OWNER, &["advance", "--id", "carrot-buy-receipt"]);
    finish(&mut game);
    let after = observe(&mut game, OWNER);
    assert_eq!(stock(&after, OWNER, "vegetable"), 1);
    assert_eq!(carrot_stock(&after), 2);
    assert_eq!(
        after["players"][OWNER]["farm"]["cells"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|cell| cell["kind"] == "field")
            .count(),
        1
    );
    checkpoint(&mut game);
    assert_replay(&mut game);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "carrot-last-plow-undo",
    );
}

#[test]
fn fishermans_apprentice_natural_fishing_transfer_free_occupation_and_strict_replay_before_last_undo()
 {
    let mut game = normal_deal(&[APPRENTICE, WOODCUTTER]);
    turn(&mut game, OWNER, 1, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        "apprentice-paid-place",
    );
    commit_card(&mut game, APPRENTICE, json!({"food":1}), "apprentice-paid");
    finish(&mut game);
    turn(&mut game, 1, 1, 0);
    place(
        &mut game,
        1,
        0,
        "fishing",
        "apprentice-other-player-fishing",
    );
    drive_until(
        &mut game,
        "Apprentice after another player's actual Fishing",
        |view| offered(view, APPRENTICE),
    );
    let offer = observe(&mut game, OWNER);
    assert_eq!(stock(&offer, OWNER, "food"), 1);
    let recipient_food = stock(&offer, 1, "food");
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    let key = effect_key(&offer, APPRENTICE);
    let trigger = offer["timing"]["operation"]["event_id"].clone();
    reject(
        &mut game,
        "apprentice-wrong-payer",
        json!({"type":"choose_effect","player":1,"key":key}),
    );
    apply_cli(
        &mut game,
        OWNER,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &key.to_string(),
            "--id",
            "apprentice-accept-and-transfer",
        ],
    );
    at_stage(&mut game, "action_choice");
    assert_eq!(game.observation["pending"]["space"], "card_grant");
    let paid = observe(&mut game, OWNER);
    assert_eq!(stock(&paid, OWNER, "food"), 0);
    assert_eq!(stock(&paid, 1, "food"), recipient_food + 1);
    let transfers: Vec<_> = paid["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "player_transfer"
                && event["result"]["recipient"] == 1
        })
        .collect();
    assert_eq!(transfers.len(), 1);
    assert_eq!(transfers[0]["actor"], OWNER);
    assert_eq!(transfers[0]["result"]["goods"], json!({"food":1}));
    equal(
        &transfers[0]["operation"]["parent_event_id"],
        &trigger,
        "transfer lost its actual Fishing trigger",
    );
    for command in paid["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|command| command["type"] == "choose_card")
    {
        let id: CardId = command["card"].as_str().unwrap().parse().unwrap();
        assert_eq!(
            agricola_core::cards::metadata(id).kind,
            agricola_core::cards::CardKind::Occupation
        );
    }
    checkpoint(&mut game);
    reject(
        &mut game,
        "apprentice-reject-major",
        json!({"type":"choose_card","player":OWNER,"card":FIREPLACE2,"cost":{"kind":"resources"}}),
    );
    commit_card(
        &mut game,
        WOODCUTTER,
        json!({}),
        "apprentice-free-own-woodcutter",
    );
    assert_eq!(stock(&observe(&mut game, OWNER), OWNER, "food"), 0);
    finish(&mut game);
    let after = observe(&mut game, OWNER);
    assert!(
        after["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(WOODCUTTER))
    );
    assert_eq!(stock(&after, 1, "food"), recipient_food + 1);
    assert_eq!(
        after["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(
                |event| event["boundary"].is_null() && event["result"]["type"] == "player_transfer"
            )
            .count(),
        1
    );
    checkpoint(&mut game);
    assert_replay(&mut game);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "apprentice-last-acceptance-undo",
    );
}

#[test]
fn businesswoman_natural_optional_zero_one_two_ordered_costs_and_strict_replay_before_last_undo() {
    for purchases in 0..=2 {
        let mut game = normal_deal(&[BUSINESSWOMAN]);
        turn(&mut game, OWNER, 1, 0);
        place(&mut game, OWNER, 0, "p5_clay_3", "businesswoman-first-clay");
        finish(&mut game);
        turn(&mut game, OWNER, 1, 1);
        let filler =
            next_command(&game.observation).expect("a real remaining first-round placement");
        assert_eq!(filler["type"], "place");
        game.apply(filler);
        finish(&mut game);
        turn(&mut game, OWNER, 2, 0);
        place(
            &mut game,
            OWNER,
            0,
            "p5_clay_3",
            "businesswoman-second-clay",
        );
        finish(&mut game);
        turn(&mut game, OWNER, 2, 1);
        let before = observe(&mut game, OWNER);
        assert!(stock(&before, OWNER, "clay") >= 6);
        let before_last = checkpoint(&mut game);
        let before_record = game.cli_for(OWNER, &["record"]);
        let before_views: Vec<_> = (0..5)
            .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
            .collect();
        place(
            &mut game,
            OWNER,
            1,
            "p5_occupation_or_family_growth",
            "businesswoman-paid-place",
        );
        commit_card(
            &mut game,
            BUSINESSWOMAN,
            json!({"food":1}),
            "businesswoman-paid",
        );
        assert_eq!(
            game.observation["lifecycle"]["operation"]["target"],
            "card-play"
        );
        checkpoint(&mut game);
        apply_cli(
            &mut game,
            OWNER,
            &["advance", "--id", "businesswoman-open-original-slots"],
        );
        at_stage(&mut game, "action_choice");
        assert_eq!(game.observation["pending"]["space"], "card_grant");
        checkpoint(&mut game);
        assert!(
            game.observation["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|command| command["type"] == "finish_action")
        );
        for (index, card, clay) in [(0, FIREPLACE2, 2), (1, FIREPLACE3, 3)]
            .into_iter()
            .take(purchases)
        {
            commit_card(
                &mut game,
                card,
                json!({"clay":clay}),
                &format!("businesswoman-slot-{index}"),
            );
            drive_until(
                &mut game,
                "next original Businesswoman slot or completion",
                |view| {
                    stable(view)
                        || (view["pending"]["space"] == "card_grant"
                            && view["pending"]["next_stage"] == "action_choice"
                            && view["lifecycle"].is_null())
                },
            );
            if index == 0 {
                checkpoint(&mut game);
                assert!(
                    game.observation["legal_actions"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|command| command["type"] == "finish_action")
                );
                reject(
                    &mut game,
                    "businesswoman-major-already-bought",
                    json!({"type":"choose_card","player":OWNER,"card":FIREPLACE2,"cost":{"kind":"resources"}}),
                );
            }
        }
        if purchases < 2 {
            apply_cli(
                &mut game,
                OWNER,
                &[
                    "finish-action",
                    "--player",
                    "0",
                    "--id",
                    "businesswoman-optional-stop",
                ],
            );
        }
        finish(&mut game);
        let after = observe(&mut game, OWNER);
        let paid_clay = [0, 2, 5][purchases];
        assert_eq!(
            stock(&after, OWNER, "clay"),
            stock(&before, OWNER, "clay") - paid_clay
        );
        assert_eq!(
            stock(&after, OWNER, "food"),
            stock(&before, OWNER, "food") - 1
        );
        let facts: Vec<_> = after["trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| {
                event["stage"] == "card_body"
                    && (event["card"]["card"] == FIREPLACE2 || event["card"]["card"] == FIREPLACE3)
            })
            .collect();
        assert_eq!(facts.len(), purchases);
        for event in facts {
            let original = &event["card"]["original_improvements"];
            assert_eq!(original["sequence_complete"], true);
            assert_eq!(
                original["plan"]["opportunities"],
                json!([{"kind":"major_or_minor","major_food_cost":0}])
            );
            assert_eq!(original["plan"]["source"]["source"]["card"], BUSINESSWOMAN);
        }
        checkpoint(&mut game);
        assert_replay(&mut game);
        last_undo(
            &mut game,
            &before_last,
            &before_record,
            &before_views,
            "businesswoman-last-occupation-undo",
        );
    }
}
