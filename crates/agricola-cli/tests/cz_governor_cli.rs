#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, Deck, Prerequisite};
use agricola_core::{Command, Game as CoreGame};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use support::{Game, canonical_replay_observation};

const GOVERNOR: &str = "107001";

fn ordinary_child(card: CardId) -> bool {
    cards::card(card).is_ok_and(|definition| {
        definition.additional_play_cost.is_empty()
            && definition.self_before_payment_receipt.is_empty()
            && definition.abilities.is_empty()
            && definition.prerequisite == Prerequisite::None
            && cards::on_play(card, 1).is_ok_and(|effects| effects.is_empty())
    })
}

fn normal_deal() -> (Game, Vec<CardId>, Vec<usize>, usize) {
    let (seed, drawn, positions, child_position) = (0..8192)
        .find_map(|seed| {
            let mut game = CoreGame::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
            if !game.initial_setup_snapshot().unwrap().hands[0].contains(&CardId::Governor) {
                return None;
            }
            game.apply(
                "probe-place",
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "p5_occupation_or_family_growth".into(),
                },
            )
            .unwrap();
            for step in 0..120 {
                let view = serde_json::to_value(game.observe(0).unwrap()).unwrap();
                if let Some(drawn) = view["governor"]["cards"].as_array() {
                    let drawn: Vec<CardId> = serde_json::from_value(json!(drawn)).unwrap();
                    if drawn.len() != 4 {
                        return None;
                    }
                    let chief = drawn.iter().position(|&card| card == CardId::Chief)?;
                    let child = drawn.iter().position(|&card| ordinary_child(card))?;
                    let mut positions = vec![chief, child];
                    positions.sort_unstable();
                    let child_position = positions
                        .iter()
                        .position(|&position| position == child)
                        .unwrap();
                    return Some((seed, drawn, positions, child_position));
                }
                let actions = view["legal_actions"].as_array().unwrap();
                let command = actions
                    .iter()
                    .find(|action| {
                        action["type"] == "choose_card"
                            && action["card"] == GOVERNOR
                            && action["cost"] == json!({"kind":"resources"})
                    })
                    .or_else(|| {
                        actions.iter().find(|action| {
                            action["type"] == "advance" || action["type"] == "finish_timing"
                        })
                    })?;
                game.apply(
                    &format!("probe-{step}"),
                    serde_json::from_value(command.clone()).unwrap(),
                )
                .unwrap();
            }
            None
        })
        .expect(
            "a bounded normal E/Cz deal has Governor and draws Chief plus an ordinary free child",
        );
    let mut game = Game::new_with_decks(seed, "e,cz");
    let own = game.cli_for(0, &["show"]);
    assert_eq!(own["decks"], json!(["cz", "e"]));
    assert!(
        own["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(GOVERNOR))
    );
    (game, drawn, positions, child_position)
}

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn stage_summary(view: &Value) -> Value {
    let mut actions = BTreeMap::new();
    for action in view["legal_actions"].as_array().unwrap() {
        *actions.entry(action["type"].as_str().unwrap()).or_insert(0) += 1;
    }
    json!({
        "round":view["round"], "current":view["current_player"],
        "decision":view["decision_player"],
        "pending":{"player":view["pending"]["player"],"space":view["pending"]["space"],"stage":view["pending"]["next_stage"]},
        "lifecycle":{"actor":view["lifecycle"]["actor"],"target":view["lifecycle"]["operation"]["target"],"boundary":view["lifecycle"]["boundary"],"choice":view["lifecycle"]["requires_choice"]},
        "timing":!view["timing"].is_null(), "governor_count":view["governor"]["count"],
        "actions":actions
    })
}

fn drive_until(game: &mut Game, goal: &str, stop: impl Fn(&Value) -> bool) {
    let mut recent = Vec::new();
    for _ in 0..180 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        recent.push(stage_summary(&game.observation));
        if recent.len() > 8 {
            recent.remove(0);
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = ["advance", "finish_timing", "finish_action"]
            .iter()
            .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
            .unwrap_or_else(|| {
                panic!(
                    "Governor continuation unavailable while waiting for {goal}: {}",
                    json!(recent)
                )
            })
            .clone();
        game.apply(command);
    }
    panic!(
        "Governor exceeded its bounded continuation route to {goal}: {}",
        json!(recent)
    );
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn food(view: &Value) -> u64 {
    view["players"][0]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0)
}

fn hand(view: &Value) -> Vec<Value> {
    view["cards"]["hand"].as_array().unwrap().clone()
}

fn retry(game: &mut Game, args: &[&str]) -> Value {
    let first = game.cli_for(0, args);
    let saved = fs::read(&game.save).unwrap();
    assert!(
        game.cli_for(0, args) == first,
        "resend changed its response"
    );
    game.cli_apply_for(0, args);
    game.restart();
    game.cli_apply_for(0, args);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "resend after restart changed the save"
    );
    game.restart();
    first
}

fn governor(game: &mut Game, choice: Value, id: &str) {
    let text = choice.to_string();
    retry(
        game,
        &[
            "choose-governor",
            "--player",
            "0",
            "--choice",
            &text,
            "--id",
            id,
        ],
    );
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before = game.cli_for(0, &["show"]);
    let response = game.request(json!({"id":id,"method":"apply","viewer":0,"command":command}));
    assert_eq!(response["ok"], false, "{id} was accepted");
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "{id} changed the save"
    );
    assert!(
        game.cli_for(0, &["show"]) == before,
        "{id} changed the owner observation"
    );
    game.restart();
}

fn assert_no_id(value: &Value, cards: &[CardId]) {
    let text = value.to_string();
    for card in cards {
        assert!(
            !text.contains(card.source_id()),
            "private occupation {card} leaked"
        );
    }
}

fn assert_owner_only(game: &mut Game, cards: &[CardId]) {
    let own = game.cli_for(0, &["show"]);
    assert_eq!(own["governor"]["cards"], json!(cards));
    for viewer in 1..5 {
        let foreign = game.cli_for(viewer, &["show"]);
        assert_eq!(foreign["governor"]["player"], 0);
        assert_eq!(foreign["governor"]["source_card"], GOVERNOR);
        assert_eq!(foreign["governor"]["count"], cards.len());
        assert!(foreign["governor"]["cards"].is_null());
        assert_eq!(foreign["legal_actions"], json!([]));
        assert_no_id(&foreign, cards);
    }
}

fn assert_replay(game: &mut Game, viewer: usize) {
    let saved = fs::read(&game.save).unwrap();
    let live = game.cli_for(viewer, &["show"]);
    let replay = game.cli_for(viewer, &["replay"]);
    assert!(
        canonical_replay_observation(replay["observation"].clone())
            == canonical_replay_observation(live),
        "public replay changed viewer {viewer}'s observation"
    );
    let path = game.save.with_file_name("governor-public-record.json");
    fs::write(&path, serde_json::to_vec(&replay["record"]).unwrap()).unwrap();
    let external = game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]);
    assert!(
        external == replay,
        "external public-record replay changed viewer {viewer}'s observation"
    );
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "read-only replay changed the save"
    );
}

fn undo_to_viewed(game: &mut Game, viewed: &Value, id: &str) {
    retry(game, &["undo", "--player", "0", "--id", id]);
    let restored = game.cli_for(0, &["show"]);
    for field in [
        "governor",
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "pending",
        "lifecycle",
        "timing",
        "current_player",
    ] {
        assert!(
            restored[field] == viewed[field],
            "post-view Undo changed {field}"
        );
    }
    assert!(restored["undo_available_for"].is_null());
    assert_replay(game, 0);
}

fn keep(game: &mut Game, positions: &[usize], id: &str) {
    governor(game, json!({"kind":"keep","positions":positions}), id);
    drive_until(game, id, |view| {
        view["lifecycle"].is_null()
            && view["pending"]["next_stage"] == "action_choice"
            && view["governor"]["count"] == 2
    });
}

#[test]
fn governor_normal_e_cz_paid_draw_private_selection_child_decline_undo_and_positional_replay() {
    let (mut game, drawn, positions, child_position) = normal_deal();
    let opening = game.cli_for(0, &["show"]);
    let foreign_hand = game.cli_for(1, &["show"])["cards"]["hand"].clone();
    reject(
        &mut game,
        "governor-unplayed",
        json!({"type":"choose_governor","player":0,"choice":{"kind":"keep","positions":[0,1]}}),
    );
    game.place("p5_occupation_or_family_growth");
    retry(
        &mut game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            GOVERNOR,
            "--id",
            "governor-play",
        ],
    );
    at_stage(&mut game, "card_payment_body");
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    assert_eq!(food(&game.observation), food(&opening));
    retry(&mut game, &["advance", "--id", "governor-pay-fee"]);
    assert_eq!(food(&game.observation), food(&opening) - 1);
    drive_until(&mut game, "private draw Body", |view| {
        view["lifecycle"]["operation"]["target"] == "occupation-private-draw"
            && view["lifecycle"]["boundary"].is_null()
            && view["lifecycle"]["requires_choice"] == false
    });
    let before_draw = game.cli_for(0, &["show"]);
    assert!(before_draw["governor"].is_null());
    assert_eq!(before_draw["undo_available_for"], 0);
    let governor_body: Vec<_> = before_draw["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == GOVERNOR)
        .collect();
    assert_eq!(governor_body.len(), 1);
    assert_eq!(governor_body[0]["card"]["payment"], json!({"food":1}));
    assert_eq!(
        before_draw["lifecycle"]["operation"]["parent_event_id"],
        governor_body[0]["operation"]["event_id"]
    );
    assert_no_id(
        &json!({"trace":before_draw["trace"],"lifecycle_trace":before_draw["lifecycle_trace"]}),
        &drawn,
    );
    retry(
        &mut game,
        &["advance", "--id", "governor-private-draw-body"],
    );
    let viewed = game.cli_for(0, &["show"]);
    assert_eq!(viewed["governor"]["cards"], json!(drawn));
    assert!(
        viewed["undo_available_for"].is_null(),
        "the actual draw closes the old checkpoint"
    );
    assert_owner_only(&mut game, &drawn);
    assert_no_id(&game.cli_for(0, &["record"]), &drawn);
    reject(
        &mut game,
        "governor-cannot-undo-private-draw",
        json!({"type":"undo","player":0}),
    );
    reject(
        &mut game,
        "governor-selection-mandatory",
        json!({"type":"finish_action","player":0}),
    );
    reject(
        &mut game,
        "governor-foreign-keep",
        json!({"type":"choose_governor","player":1,"choice":{"kind":"keep","positions":positions}}),
    );
    for invalid in [
        json!([0, 0]),
        json!([1, 0]),
        json!([0, 4]),
        json!([0]),
        json!([0, 1, 2]),
        json!([-1, 1]),
    ] {
        reject(
            &mut game,
            "governor-invalid-positions",
            json!({"type":"choose_governor","player":0,"choice":{"kind":"keep","positions":invalid}}),
        );
    }
    reject(
        &mut game,
        "governor-forged-source",
        json!({"type":"choose_governor","player":0,"choice":{"kind":"keep","positions":positions,"source_card":"107004"}}),
    );
    reject(
        &mut game,
        "governor-premature-child",
        json!({"type":"choose_governor","player":0,"choice":{"kind":"play","position":0,"cost":{"kind":"resources"}}}),
    );

    let pair: Vec<_> = positions.iter().map(|&position| drawn[position]).collect();
    keep(&mut game, &positions, "governor-keep-decline");
    assert_owner_only(&mut game, &pair);
    let kept = game.cli_for(0, &["show"]);
    for card in &pair {
        assert!(hand(&kept).contains(&json!(card)));
    }
    for card in drawn.iter().filter(|card| !pair.contains(card)) {
        assert!(!hand(&kept).contains(&json!(card)));
    }
    assert!(
        kept["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "finish_action")
    );
    retry(
        &mut game,
        &[
            "finish-action",
            "--player",
            "0",
            "--id",
            "governor-keep-both",
        ],
    );
    drive_until(&mut game, "declined child handoff", settled);
    let declined = game.cli_for(0, &["show"]);
    assert_eq!(food(&declined), food(&viewed));
    for card in &pair {
        assert!(hand(&declined).contains(&json!(card)));
    }
    assert_no_id(&game.cli_for(0, &["record"]), &drawn);
    assert_replay(&mut game, 0);
    assert_replay(&mut game, 1);
    undo_to_viewed(&mut game, &viewed, "governor-undo-decline");

    keep(&mut game, &positions, "governor-keep-direct-child");
    let choices = game.cli_for(0, &["show"]);
    let chief_position = pair.iter().position(|&card| card == CardId::Chief).unwrap();
    let play = json!({"kind":"play","position":child_position,"cost":{"kind":"resources"}});
    assert!(
        choices["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_governor" && action["choice"] == play)
    );
    assert!(
        choices["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| !(action["type"] == "choose_governor"
                && action["choice"]["kind"] == "play"
                && action["choice"]["position"] == chief_position)),
        "free occupation fee must retain Chief's printed Food2 cost"
    );
    reject(
        &mut game,
        "governor-unpaid-chief",
        json!({"type":"choose_governor","player":0,"choice":{"kind":"play","position":chief_position,"cost":{"kind":"resources"}}}),
    );
    reject(
        &mut game,
        "governor-foreign-child",
        json!({"type":"choose_governor","player":1,"choice":play}),
    );
    reject(
        &mut game,
        "governor-child-outside-pair",
        json!({"type":"choose_governor","player":0,"choice":{"kind":"play","position":2,"cost":{"kind":"resources"}}}),
    );
    reject(
        &mut game,
        "governor-child-unknown-cost",
        json!({"type":"choose_governor","player":0,"choice":{"kind":"play","position":child_position,"cost":{"kind":"resources","food":0}}}),
    );
    let activation = governor_body[0]["operation"]["event_id"].clone();
    reject(
        &mut game,
        "governor-child-forged-fee-source",
        json!({"type":"choose_governor","player":0,"choice":{"kind":"play","position":child_position,"cost":{"kind":"occupation_fee_discount","source":{"card":GOVERNOR,"owner":0,"event_id":activation,"round":1}}}}),
    );
    let child = pair[child_position];
    retry(
        &mut game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            child.source_id(),
            "--id",
            "governor-direct-child",
        ],
    );
    at_stage(&mut game, "card_body");
    assert_eq!(game.observation["pending"]["card"]["card"], json!(child));
    assert_eq!(game.observation["pending"]["card"]["payment"], json!({}));
    drive_until(&mut game, "direct child handoff", settled);
    let played = game.cli_for(0, &["show"]);
    assert_eq!(food(&played), food(&viewed));
    assert!(
        played["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .contains(&json!(child))
    );
    assert!(!hand(&played).contains(&json!(child)));
    let child_events: Vec<_> = played["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["card"]["card"] == json!(child))
        .collect();
    for stage in ["card_before", "card_body", "card_after"] {
        assert_eq!(
            child_events
                .iter()
                .filter(|event| event["stage"] == stage)
                .count(),
            1,
            "child did not use ordinary {stage}"
        );
    }
    assert!(
        child_events.iter().all(|event| {
            !event["stage"]
                .as_str()
                .unwrap()
                .starts_with("card_payment_")
        }),
        "an empty ordinary card cost must not invent a payment operation"
    );
    let record = game.cli_for(0, &["record"]);
    let decisions: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "choose_governor")
        .collect();
    assert_eq!(decisions.len(), 2);
    assert_eq!(
        decisions[0]["command"],
        json!({"type":"choose_governor","player":0,"choice":{"kind":"keep","positions":positions}})
    );
    assert_eq!(
        decisions[1]["command"],
        json!({"type":"choose_governor","player":0,"choice":play})
    );
    assert!(!decisions[1]["command"].to_string().contains("event_id"));
    assert!(
        !decisions[1]["command"]
            .to_string()
            .contains(child.source_id())
    );
    let unplayed: Vec<_> = drawn
        .iter()
        .copied()
        .filter(|&card| card != child)
        .collect();
    assert_no_id(&record, &unplayed);
    let foreign = game.cli_for(1, &["show"]);
    assert_eq!(foreign["cards"]["hand"], foreign_hand);
    assert_no_id(&foreign, &unplayed);
    assert_replay(&mut game, 0);
    assert_replay(&mut game, 1);
    undo_to_viewed(&mut game, &viewed, "governor-undo-direct-child");

    keep(&mut game, &positions, "governor-keep-position-child");
    governor(&mut game, play, "governor-position-child");
    drive_until(&mut game, "positional child handoff", settled);
    let final_view = game.cli_for(0, &["show"]);
    assert!(
        final_view["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .contains(&json!(child))
    );
    assert_eq!(food(&final_view), food(&viewed));
    assert_replay(&mut game, 0);
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(
        save["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["id"] == "governor-position-child")
            .count(),
        1
    );
    game.restart();
}
