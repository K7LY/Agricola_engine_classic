#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, CardKind, Deck, Prerequisite};
use serde_json::{Value, json};
use std::fs;
use support::Game;

const TEACHER: &str = "107004";
const FILLER: &[&str] = &[
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_wood_4",
    "p5_clay_3",
    "grain_seeds",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn plain_occupation(hand: &[CardId]) -> Option<String> {
    hand.iter().find_map(|&id| {
        let card = cards::card(id).ok()?;
        (card.kind == CardKind::Occupation
            && card.additional_play_cost.is_empty()
            && card.self_before_payment_receipt.is_empty()
            && card.abilities.is_empty()
            && card.modifiers.is_empty()
            && card.prerequisite == Prerequisite::None
            && [1, 2]
                .into_iter()
                .all(|round| cards::on_play(id, round).is_ok_and(|effects| effects.is_empty()))
            && id != CardId::TeacherOfNations)
            .then(|| id.to_string())
    })
}

fn normal_deal() -> (Game, String, String) {
    let (seed, own, foreign) = std::iter::once(5)
        .chain(0..256)
        .find_map(|seed| {
            let core = agricola_core::Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
            let hands = core.initial_setup_snapshot().unwrap().hands;
            hands[0].contains(&CardId::TeacherOfNations).then_some(())?;
            Some((
                seed,
                plain_occupation(&hands[0])?,
                plain_occupation(&hands[1])?,
            ))
        })
        .expect("a normal E/Cz deal provides Teacher and ordinary occupations in both hands");
    let game = Game::new_with_decks(seed, "e,cz");
    assert_eq!(game.observation["decks"], json!(["cz", "e"]));
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(TEACHER))
    );
    (game, own, foreign)
}

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn drive_until(game: &mut Game, reserved: &[&str], stop: impl Fn(&Value) -> bool) {
    for _ in 0..900 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = game.observation["timing"]["choices"]
            .as_array()
            .and_then(|choices| {
                choices.iter().find(|choice| choice["execution"] == "mandatory")
            })
            .and_then(|choice| {
                actions.iter().find(|action| {
                    action["type"] == "choose_effect" && action["key"] == choice["key"]
                })
            })
            .or_else(|| {
                [
                    "advance",
                    "finish_timing",
                    "finish_action",
                    "choose_traveling_players",
                ]
                .iter()
                .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
            })
        .or_else(|| {
            actions.iter().find(|action| {
                action["type"] == "place"
                    && FILLER.contains(&action["space"].as_str().unwrap())
                    && !reserved.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Teacher route stopped: round={}, player={}, pending={}, lifecycle={}, timing={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["lifecycle"],
                game.observation["timing"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Teacher route exceeded its two-round continuation bound");
}

fn turn(game: &mut Game, round: u8, player: usize, used: usize, reserved: &[&str]) {
    drive_until(game, reserved, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == player
            && settled(view)
            && view["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|worker| !worker.is_null())
                .count()
                == used
    });
}

fn food(view: &Value, player: usize) -> u64 {
    view["players"][player]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0)
}

fn owned(view: &Value, player: usize, card: &str) -> bool {
    view["cards"]["owned"][player]
        .as_array()
        .unwrap()
        .contains(&json!(card))
}

fn body<'a>(view: &'a Value, player: usize, card: &str) -> &'a Value {
    let events: Vec<_> = view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "card_body"
                && event["actor"] == player
                && event["card"]["card"] == card
        })
        .collect();
    assert_eq!(events.len(), 1, "{card} must have one successful Body");
    events[0]
}

fn receipts(view: &Value) -> Vec<&Value> {
    view["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "ability_receipt"
                && event["result"]["source"]["source"]["source"]["card"] == TEACHER
        })
        .collect()
}

fn retry(game: &mut Game, player: usize, args: &[&str]) {
    game.cli_apply_for(player, args);
    let accepted = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(player, args);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "retry changed the private save"
    );
    game.restart();
}

fn choose(game: &mut Game, player: usize, card: &str, cost: &Value, id: &str) {
    retry(
        game,
        player,
        &[
            "choose-card",
            "--player",
            &player.to_string(),
            "--card",
            card,
            "--cost",
            &cost.to_string(),
            "--id",
            id,
        ],
    );
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let choice = save["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == id)
        .unwrap();
    assert_eq!(choice["command"]["cost"], *cost);
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, &[], |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn observe(game: &mut Game, player: usize) -> Value {
    let response = game.request(json!({"id":"teacher-observe","method":"observe","player":player}));
    assert_eq!(response["ok"], true);
    response["result"].clone()
}

fn recovered_core(game: &Game) -> agricola_core::Game {
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let mut core = agricola_core::Game::with_decks(
        saved["seed"].as_u64().unwrap(),
        saved["starting_player"].as_u64().unwrap() as usize,
        serde_json::from_value(saved["decks"].clone()).unwrap(),
    )
    .unwrap();
    for entry in saved["recovery_commands"].as_array().unwrap() {
        assert_eq!(entry["source"], "human");
        core.apply(
            entry["id"].as_str().unwrap(),
            serde_json::from_value(entry["command"].clone()).unwrap(),
        )
        .expect("accepted Teacher command reconstructs");
    }
    core.validate()
        .expect("reconstructed Teacher state validates");
    core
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
                &format!("teacher-public-replay-{next_id}"),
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
            core.apply_bot(&format!("teacher-public-replay-{next_id}"), command)
                .expect("public replay decision succeeds");
            next_id += 1;
        }
    }
    core.validate()
        .expect("reconstructed public replay validates");
    core
}

fn assert_replay(game: &mut Game) {
    assert!(settled(&game.observation));
    let saved = fs::read(&game.save).unwrap();
    let core = recovered_core(game);
    let record = game.cli(&["record"]);
    let path = game.save.with_file_name("teacher-public-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed.replay().expect("Teacher public decisions replay");
    replayed
        .validate()
        .expect("Teacher public replay validates");
    assert!(
        serde_json::to_value(public_replay_core(&typed)).unwrap()["state"]
            == serde_json::to_value(&core).unwrap()["state"],
        "Teacher public replay changed raw State"
    );
    assert!(
        serde_json::to_value(replayed.record()).unwrap() == record,
        "Teacher public replay changed the complete record"
    );
    for player in 0..5 {
        let live = without_undo_ui(observe(game, player));
        let replay = game.cli_for(player, &["replay"]);
        assert!(
            without_undo_ui(replay["observation"].clone()) == live,
            "Teacher CLI replay changed viewer {player}"
        );
        assert!(
            replay["record"] == record,
            "Teacher CLI replay changed the complete record"
        );
        assert!(
            without_undo_ui(serde_json::to_value(replayed.observe(player).unwrap()).unwrap())
                == live,
            "Teacher Core replay changed viewer {player}"
        );
        assert!(
            game.cli_for(player, &["replay", "--record", path.to_str().unwrap()]) == replay,
            "Teacher external record changed replay"
        );
    }
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "Teacher read-only replay changed the save"
    );
}

fn undo(game: &mut Game, player: usize, state: &Value, views: &[Value], record: &Value, id: &str) {
    retry(
        game,
        player,
        &["undo", "--player", &player.to_string(), "--id", id],
    );
    assert!(
        serde_json::to_value(recovered_core(game)).unwrap()["state"] == *state,
        "Teacher Undo changed raw State"
    );
    for (player, before) in views.iter().enumerate() {
        assert!(
            without_undo_ui(observe(game, player)) == without_undo_ui(before.clone()),
            "Teacher Undo changed viewer {player}"
        );
    }
    assert!(
        game.cli(&["record"]) == *record,
        "Teacher Undo changed the complete record"
    );
}

fn reject(game: &mut Game, player: usize, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({
        "id":id, "method":"apply", "viewer":player, "command":command
    }));
    assert_eq!(rejected["ok"], false, "{id} was unexpectedly accepted");
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "{id} changed the save"
    );
    game.restart();
}

fn activate_teacher(game: &mut Game) -> Value {
    turn(game, 1, 0, 0, &["occupation"]);
    let before = food(&game.observation, 0);
    game.place("occupation");
    choose(
        game,
        0,
        TEACHER,
        &json!({"kind":"resources"}),
        "teacher-activation",
    );
    drive_until(game, &[], settled);
    assert!(owned(&game.observation, 0, TEACHER));
    assert_eq!(food(&game.observation, 0), before);
    let played = body(&game.observation, 0, TEACHER);
    assert_eq!(played["card"]["payment"], json!({}));
    assert!(played["card"]["occupation_fee_discount"].is_null());
    assert!(receipts(&game.observation).is_empty());
    json!({"kind":"physical", "source":{
        "card":TEACHER, "owner":0, "activation_event_id":played["operation"]["event_id"]
    }})
}

#[test]
fn teacher_normal_e_cz_deal_full_fee_has_no_income_and_undoes_after_public_replay() {
    let (mut game, _, foreign) = normal_deal();
    let source = activate_teacher(&mut game);
    turn(&mut game, 1, 1, 0, &["p5_occupation_or_family_growth"]);
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let before_state = serde_json::to_value(recovered_core(&game)).unwrap()["state"].clone();
    let before_views: Vec<_> = (0..5).map(|player| observe(&mut game, player)).collect();

    game.place("p5_occupation_or_family_growth");
    let discount = json!({"kind":"occupation_fee_discount","source":source});
    for cost in [json!({"kind":"resources"}), discount.clone()] {
        assert!(
            game.observation["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| {
                    action["type"] == "choose_card"
                        && action["player"] == 1
                        && action["card"] == foreign
                        && action["cost"] == cost
                })
        );
    }
    choose(
        &mut game,
        1,
        &foreign,
        &json!({"kind":"resources"}),
        "teacher-full-fee-choice",
    );
    at_stage(&mut game, "card_payment_body");
    let fee = game.observation["pending"]["card"]["payment"]["food"]
        .as_u64()
        .unwrap();
    assert_eq!(
        fee, 1,
        "the first physical five-player occupation costs one Food"
    );
    assert_eq!(food(&game.observation, 1), food(&before, 1));
    retry(
        &mut game,
        1,
        &["advance", "--id", "teacher-full-fee-payment"],
    );
    assert_eq!(food(&game.observation, 1), food(&before, 1) - fee);
    assert_eq!(food(&game.observation, 0), food(&before, 0));
    assert!(!owned(&game.observation, 1, &foreign));
    at_stage(&mut game, "card_body");
    retry(&mut game, 1, &["advance", "--id", "teacher-full-fee-body"]);
    drive_until(&mut game, &[], settled);
    assert_eq!(food(&game.observation, 1), food(&before, 1) - fee);
    assert_eq!(food(&game.observation, 0), food(&before, 0));
    assert!(receipts(&game.observation).is_empty());
    assert_eq!(
        body(&game.observation, 1, &foreign)["card"]["payment"],
        json!({"food":fee})
    );
    assert!(body(&game.observation, 1, &foreign)["card"]["occupation_fee_discount"].is_null());
    assert_replay(&mut game);
    undo(
        &mut game,
        1,
        &before_state,
        &before_views,
        &before_record,
        "teacher-undo-full-fee",
    );
}

#[test]
fn teacher_normal_e_cz_deal_optional_fee_income_survives_restart_retry_undo_and_public_replay() {
    let (mut game, _, foreign) = normal_deal();
    let source = activate_teacher(&mut game);
    turn(&mut game, 1, 1, 0, &["p5_occupation_or_family_growth"]);
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let before_state = serde_json::to_value(recovered_core(&game)).unwrap()["state"].clone();
    let before_views: Vec<_> = (0..5).map(|player| observe(&mut game, player)).collect();

    let discount = json!({"kind":"occupation_fee_discount","source":source});

    game.place("p5_occupation_or_family_growth");
    for (field, value) in [
        ("owner", json!(1)),
        (
            "activation_event_id",
            json!(source["source"]["activation_event_id"].as_u64().unwrap() + 1),
        ),
        ("round", json!(2)),
        ("card", json!(foreign)),
    ] {
        let mut invalid_source = source.clone();
        invalid_source["source"][field] = value;
        reject(
            &mut game,
            1,
            &format!("teacher-invalid-source-{field}"),
            json!({
                "type":"choose_card", "player":1, "card":foreign,
                "cost":{"kind":"occupation_fee_discount","source":invalid_source}
            }),
        );
    }
    reject(
        &mut game,
        1,
        "teacher-random-missing-cost",
        json!({
            "type":"choose_random_occupation", "player":1
        }),
    );
    let action = game.observation["pending"]["action_event_id"].clone();
    choose(&mut game, 1, &foreign, &discount, "teacher-discount-choice");
    assert_eq!(food(&game.observation, 0), food(&before, 0));
    at_stage(&mut game, "card_body");
    let payment = json!({});
    assert_eq!(game.observation["pending"]["card"]["payment"], payment);
    assert_eq!(
        game.observation["pending"]["card"]["occupation_fee_discount"],
        source
    );
    assert_eq!(food(&game.observation, 1), food(&before, 1));
    assert_eq!(food(&game.observation, 0), food(&before, 0));
    assert!(!owned(&game.observation, 1, &foreign));
    assert!(
        game.observation["trace"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| {
                event["stage"] != "card_payment_body" || event["card"]["card"] != foreign
            })
    );
    retry(&mut game, 1, &["advance", "--id", "teacher-discount-body"]);
    assert!(owned(&game.observation, 1, &foreign));
    assert_eq!(food(&game.observation, 0), food(&before, 0));
    let played = body(&game.observation, 1, &foreign).clone();
    assert_eq!(played["operation"]["target"], "card-play");
    assert_eq!(played["operation"]["parent_event_id"], action);
    assert_eq!(played["card"]["payment"], payment);
    assert_eq!(played["card"]["occupation_fee_discount"], source);

    drive_until(&mut game, &[], |view| {
        view["timing"]["player"] == 0
            && view["timing"]["choices"].as_array().is_some_and(|choices| {
                choices.iter().any(|choice| {
                    choice["source_card"] == TEACHER && choice["execution"] == "mandatory"
                })
            })
    });
    assert_eq!(game.observation["undo_available_for"], 1);
    assert!(receipts(&game.observation).is_empty());
    let before_income_choice = fs::read(&game.save).unwrap();
    drive_until(&mut game, &[], |view| {
        view["lifecycle"]["subject"]["type"] == "ability_receipt"
            && view["lifecycle"]["subject"]["source"]["source"] == source
            && view["lifecycle"]["boundary"].is_null()
    });
    let receipt = game.observation["lifecycle"].clone();
    assert_eq!(receipt["actor"], 0);
    assert_eq!(receipt["operation"]["target"], "goods-receive");
    assert_eq!(
        receipt["operation"]["parent_event_id"],
        played["operation"]["event_id"]
    );
    assert_eq!(
        receipt["subject"]["source"],
        json!({"key":{"kind":"ability","instance_id":source["source"]["activation_event_id"],"ability_index":0},
            "source":source,"trigger_event_id":played["operation"]["event_id"]})
    );
    assert_eq!(receipt["subject"]["from"], json!({"kind":"general_stock"}));
    assert_eq!(receipt["subject"]["goods"], json!({"food":1}));
    assert_eq!(food(&game.observation, 0), food(&before, 0));
    retry(&mut game, 0, &["advance", "--id", "teacher-income-body"]);
    assert_eq!(food(&game.observation, 0), food(&before, 0) + 1);
    assert_eq!(food(&game.observation, 1), food(&before, 1));
    drive_until(&mut game, &[], settled);
    let received = receipts(&game.observation);
    assert_eq!(received.len(), 1);
    assert_eq!(received[0]["actor"], 0);
    assert_eq!(received[0]["operation"], receipt["operation"]);
    assert_eq!(
        received[0]["result"]["source"],
        receipt["subject"]["source"]
    );
    assert_eq!(
        received[0]["result"]["from"],
        json!({"kind":"general_stock"})
    );
    assert_eq!(received[0]["result"]["goods"], json!({"food":1}));
    let record = game.cli(&["record"]);
    let choices: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_card" && entry["command"]["card"] == foreign
        })
        .collect();
    assert_eq!(choices.len(), 1);
    let public_discount = json!({"kind":"occupation_fee_discount", "source":{
        "kind":"physical", "source":{"card":TEACHER,"owner":0,"round":1}
    }});
    assert_eq!(choices[0]["command"]["cost"], public_discount);
    let public_wire = serde_json::to_string(&record).unwrap();
    assert!(
        !public_wire.contains("activation_event_id") && !public_wire.contains("lease_event_id"),
        "public Teacher record contains runtime source IDs"
    );
    assert!(game.observation["undo_available_for"].is_null());
    let completed = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({
        "id":"teacher-undo-after-foreign-income", "method":"apply", "viewer":1,
        "command":{"type":"undo","player":1}
    }));
    assert_eq!(rejected["ok"], false);
    assert_eq!(
        rejected["error"],
        agricola_core::RuleError::UndoUnavailable.to_string()
    );
    assert!(
        fs::read(&game.save).unwrap() == completed,
        "rejected foreign-income Undo changed the save"
    );
    game.restart();
    assert_replay(&mut game);

    fs::write(&game.save, before_income_choice).unwrap();
    game.observation = game.cli(&["show"]);
    game.observe_decision();
    game.restart();
    assert_eq!(game.observation["undo_available_for"], 1);
    undo(
        &mut game,
        1,
        &before_state,
        &before_views,
        &before_record,
        "teacher-undo-discount",
    );
}

#[test]
fn teacher_normal_e_cz_deal_owner_has_no_income_and_zero_fee_cannot_use_discount() {
    let (mut game, own, foreign) = normal_deal();
    let source = activate_teacher(&mut game);
    let discount = json!({"kind":"occupation_fee_discount","source":source});
    turn(&mut game, 1, 0, 1, &["p5_occupation_or_family_growth"]);
    let before = food(&game.observation, 0);
    game.place("p5_occupation_or_family_growth");
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "choose_card"
                    && action["card"] == own
                    && action["cost"] == discount
            })
    );
    choose(&mut game, 0, &own, &discount, "teacher-self-choice");
    at_stage(&mut game, "card_body");
    assert_eq!(game.observation["pending"]["card"]["payment"], json!({}));
    drive_until(&mut game, &[], settled);
    assert!(owned(&game.observation, 0, &own));
    assert_eq!(food(&game.observation, 0), before);
    assert_eq!(
        body(&game.observation, 0, &own)["card"]["occupation_fee_discount"],
        source
    );
    assert!(receipts(&game.observation).is_empty());
    assert_replay(&mut game);

    turn(&mut game, 2, 1, 0, &["occupation"]);
    let before = [food(&game.observation, 0), food(&game.observation, 1)];
    game.place("occupation");
    let choices = game.observation["legal_actions"].as_array().unwrap();
    assert!(choices.iter().any(|action| {
        action["type"] == "choose_card"
            && action["card"] == foreign
            && action["cost"] == json!({"kind":"resources"})
    }));
    assert!(
        choices
            .iter()
            .all(|action| action["cost"]["kind"] != "occupation_fee_discount")
    );
    reject(
        &mut game,
        1,
        "teacher-zero-fee-discount",
        json!({
            "type":"choose_card", "player":1, "card":foreign, "cost":discount
        }),
    );
    choose(
        &mut game,
        1,
        &foreign,
        &json!({"kind":"resources"}),
        "teacher-zero-fee-choice",
    );
    at_stage(&mut game, "card_body");
    assert_eq!(game.observation["pending"]["card"]["payment"], json!({}));
    drive_until(&mut game, &[], settled);
    assert!(owned(&game.observation, 1, &foreign));
    assert_eq!(
        [food(&game.observation, 0), food(&game.observation, 1)],
        before
    );
    assert!(receipts(&game.observation).is_empty());
    assert_replay(&mut game);
}
