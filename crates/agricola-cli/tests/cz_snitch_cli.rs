#[allow(dead_code)]
mod support;

use agricola_core::Game as CoreGame;
use agricola_core::cards::{self, CardId, CardKind, Deck, Prerequisite};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const SNITCH: &str = "107010";
const FILLER: &[&str] = &[
    "day_laborer",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_clay_3",
    "grain_seeds",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
    "p5_wood_4",
    "forest",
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
            && [1, 2, 3]
                .into_iter()
                .all(|round| cards::on_play(id, round).is_ok_and(|effects| effects.is_empty())))
        .then(|| id.to_string())
    })
}

fn normal_deal() -> (Game, String, String, String) {
    let (seed, next, foreign) = (0..16_384)
        .find_map(|seed| {
            let core = CoreGame::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
            let hands = core.initial_setup_snapshot().unwrap().hands;
            (hands[0].contains(&CardId::Snitch) && hands[0].contains(&CardId::Woodcutter))
                .then_some(())?;
            Some((
                seed,
                plain_occupation(&hands[0])?,
                plain_occupation(&hands[1])?,
            ))
        })
        .expect("a normal E/Cz deal provides Snitch, Woodcutter and ordinary occupations");
    let game = Game::new_with_decks(seed, "e,cz");
    let target = CardId::Woodcutter.to_string();
    let definition = cards::card(CardId::Woodcutter).unwrap();
    assert!(definition.additional_play_cost.is_empty());
    assert!(definition.self_before_payment_receipt.is_empty());
    assert_eq!(definition.prerequisite, Prerequisite::None);
    assert!(cards::on_play(CardId::Woodcutter, 1).unwrap().is_empty());
    assert_eq!(game.observation["decks"], json!(["cz", "e"]));
    for card in [SNITCH, target.as_str(), next.as_str()] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card)),
            "seed {seed} did not normally deal {card}"
        );
    }
    assert_eq!(
        game.observation["cards"]["face_down_occupations"],
        json!([])
    );
    (game, target, next, foreign)
}

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn drive_until(game: &mut Game, reserved: &[&str], stop: impl Fn(&Value) -> bool) {
    for _ in 0..1800 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let mandatory = game.observation["timing"]["choices"]
            .as_array()
            .and_then(|choices| {
                choices
                    .iter()
                    .find(|choice| choice["execution"] == "mandatory")
            });
        let command = actions
            .iter()
            .find(|action| action["type"] == "advance")
            .or_else(|| {
                mandatory.and_then(|choice| {
                    actions.iter().find(|action| {
                        ["choose_effect", "choose_effect_option"]
                            .contains(&action["type"].as_str().unwrap())
                            && action["key"] == choice["key"]
                    })
                })
            })
            .or_else(|| {
                ["finish_timing", "finish_action", "choose_traveling_players"]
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
                    "Snitch route stopped: round={}, player={}, pending={}, lifecycle={}, timing={}",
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
    panic!("Snitch route exceeded its three-round continuation bound");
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

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn owned(view: &Value, player: usize, card: &str) -> bool {
    view["cards"]["owned"][player]
        .as_array()
        .unwrap()
        .contains(&json!(card))
}

fn card_body<'a>(view: &'a Value, player: usize, card: &str) -> &'a Value {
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

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before = game.observation.clone();
    let rejected = game.request(json!({
        "id":id, "method":"apply", "viewer":0, "command":command
    }));
    assert_eq!(rejected["ok"], false, "{id} was unexpectedly accepted");
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "{id} changed the save"
    );
    game.restart();
    assert_eq!(game.observation, before);
}

fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, &[], |view| {
        view["pending"]["next_stage"] == stage
            && view["lifecycle"].is_null()
            && view["timing"].is_null()
    });
}

fn play_to_body(game: &mut Game, player: usize, card: &str, fee: u64, suffix: &str) {
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "choose_card"
                    && action["player"] == player
                    && action["card"] == card
                    && action["cost"] == json!({"kind":"resources"})
            })
    );
    let before = stock(&game.observation, player, "food");
    retry(
        game,
        player,
        &[
            "choose-card",
            "--player",
            &player.to_string(),
            "--card",
            card,
            "--id",
            &format!("snitch-card-choice-{suffix}"),
        ],
    );
    if fee > 0 {
        at_stage(game, "card_payment_body");
        assert_eq!(
            game.observation["pending"]["card"]["payment"],
            json!({"food":fee})
        );
        assert_eq!(stock(&game.observation, player, "food"), before);
        assert!(!owned(&game.observation, player, card));
        retry(
            game,
            player,
            &["advance", "--id", &format!("snitch-payment-{suffix}")],
        );
        assert_eq!(stock(&game.observation, player, "food"), before - fee);
        assert!(!owned(&game.observation, player, card));
    }
    at_stage(game, "card_body");
    assert_eq!(stock(&game.observation, player, "food"), before - fee);
    assert!(!owned(&game.observation, player, card));
    retry(
        game,
        player,
        &["advance", "--id", &format!("snitch-card-body-{suffix}")],
    );
    assert!(owned(&game.observation, player, card));
    assert_eq!(
        card_body(&game.observation, player, card)["card"]["payment"],
        if fee == 0 {
            json!({})
        } else {
            json!({"food":fee})
        }
    );
}

fn offer(view: &Value) -> Option<&Value> {
    view["timing"]["choices"]
        .as_array()?
        .iter()
        .find(|choice| choice["source_card"] == SNITCH)
}

fn play_snitch(game: &mut Game, suffix: &str) -> Value {
    game.place("p5_occupation_or_family_growth");
    play_to_body(game, 0, SNITCH, 1, suffix);
    drive_until(game, &[], |view| offer(view).is_some());
    assert_eq!(game.observation["timing"]["boundary"], "after");
    assert_eq!(game.observation["decision_player"], 0);
    let offered = offer(&game.observation).unwrap();
    assert_eq!(offered["execution"], "optional");
    assert_eq!(offered["effect"]["kind"], "deactivate_occupation");
    offered.clone()
}

fn assert_replay(game: &mut Game) {
    assert!(settled(&game.observation));
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Snitch public replay changed the observation"
    );
}

fn accept(game: &mut Game, offered: &Value, target: &str, suffix: &str) {
    let choice = json!({
        "type":"choose_effect_option", "player":0, "key":offered["key"],
        "option":{"kind":"deactivate_occupation", "card":target, "goods":{"food":5}}
    });
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .contains(&choice)
    );
    let before = game.observation.clone();
    retry(
        game,
        0,
        &[
            "choose-effect-option",
            "--player",
            "0",
            "--key",
            &offered["key"].to_string(),
            "--option",
            &choice["option"].to_string(),
            "--id",
            &format!("snitch-option-{suffix}"),
        ],
    );
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert!(
        saved["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["id"] == format!("snitch-option-{suffix}") && entry["command"] == choice
            })
    );
    drive_until(game, &[], |view| {
        view["lifecycle"]["subject"]["type"] == "ability_receipt"
            && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == SNITCH
            && view["lifecycle"]["boundary"].is_null()
    });
    let receipt = game.observation["lifecycle"].clone();
    let activation = card_body(&game.observation, 0, SNITCH)["operation"]["event_id"].clone();
    assert_eq!(receipt["actor"], 0);
    assert_eq!(receipt["operation"]["target"], "goods-receive");
    assert_eq!(receipt["operation"]["parent_event_id"], activation);
    assert_eq!(
        receipt["subject"]["source"],
        json!({
            "key":offered["key"], "source":{"kind":"physical","source":{"card":SNITCH,"owner":0,
            "activation_event_id":activation}}, "trigger_event_id":activation
        })
    );
    assert_eq!(receipt["subject"]["from"], json!({"kind":"general_stock"}));
    assert_eq!(receipt["subject"]["goods"], json!({"food":5}));
    assert_eq!(
        stock(&game.observation, 0, "food"),
        stock(&before, 0, "food")
    );
    assert_eq!(
        game.observation["cards"]["face_down_occupations"],
        json!([])
    );
    retry(
        game,
        0,
        &["advance", "--id", &format!("snitch-reward-body-{suffix}")],
    );
    assert_eq!(
        stock(&game.observation, 0, "food"),
        stock(&before, 0, "food") + 5
    );
    assert_eq!(
        game.observation["cards"]["face_down_occupations"],
        json!([target])
    );
    assert!(owned(&game.observation, 0, target));
    assert!(owned(&game.observation, 0, SNITCH));
    drive_until(game, &[], settled);
    let receipts: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "ability_receipt"
                && event["result"]["source"]["source"]["source"]["card"] == SNITCH
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["actor"], 0);
    assert_eq!(receipts[0]["operation"], receipt["operation"]);
    assert_eq!(
        receipts[0]["result"]["source"],
        receipt["subject"]["source"]
    );
    assert_eq!(
        receipts[0]["result"]["from"],
        json!({"kind":"general_stock"})
    );
    assert_eq!(receipts[0]["result"]["goods"], json!({"food":5}));
    let public =
        game.request(json!({"id":format!("snitch-public-{suffix}"),"method":"observe","player":4}));
    assert_eq!(public["ok"], true);
    assert_eq!(
        public["result"]["cards"]["face_down_occupations"],
        json!([target])
    );
    assert!(owned(&public["result"], 0, target));
    assert!(owned(&public["result"], 0, SNITCH));
    let record = game.cli(&["record"]);
    let decisions: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_effect_option"
                && entry["command"]["effect"]["source_card"] == SNITCH
        })
        .collect();
    assert_eq!(decisions.len(), 1);
    assert_eq!(
        decisions[0]["command"],
        json!({
            "type":"choose_effect_option", "player":0,
            "effect":{"kind":"ability","source_card":SNITCH,"ability_index":0},
            "option":choice["option"]
        })
    );
    assert!(decisions[0]["command"].get("key").is_none());
    assert_replay(game);
}

#[test]
fn snitch_normal_e_cz_deal_deactivates_at_body_preserves_physical_fees_and_replays_after_undo() {
    let (mut game, target, next, foreign) = normal_deal();
    game.place("occupation");
    play_to_body(&mut game, 0, &target, 0, "target");
    drive_until(&mut game, &[], settled);
    turn(&mut game, 1, 1, 0, &["p5_occupation_or_family_growth"]);
    game.place("p5_occupation_or_family_growth");
    play_to_body(&mut game, 1, &foreign, 1, "foreign");
    drive_until(&mut game, &[], settled);
    assert!(owned(&game.observation, 1, &foreign));

    turn(
        &mut game,
        2,
        0,
        0,
        &["p5_occupation_or_family_growth", "forest"],
    );
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let offered = play_snitch(&mut game, "first");
    for (label, card, reward) in [
        ("self", SNITCH, json!({"food":5})),
        ("foreign", foreign.as_str(), json!({"food":5})),
        ("wrong-reward", target.as_str(), json!({"food":6})),
    ] {
        reject(
            &mut game,
            &format!("snitch-invalid-{label}"),
            json!({
                "type":"choose_effect_option", "player":0, "key":offered["key"],
                "option":{"kind":"deactivate_occupation", "card":card, "goods":reward}
            }),
        );
    }
    accept(&mut game, &offered, &target, "first");
    assert!(owned(&game.observation, 1, &foreign));

    retry(
        &mut game,
        0,
        &["undo", "--player", "0", "--id", "snitch-undo"],
    );
    for field in [
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "pending",
        "lifecycle",
        "timing",
    ] {
        assert_eq!(
            game.observation[field], before[field],
            "Undo changed {field}"
        );
    }
    assert_eq!(game.cli(&["record"]), before_record);
    assert_replay(&mut game);
    let offered = play_snitch(&mut game, "replayed");
    accept(&mut game, &offered, &target, "replayed");

    turn(&mut game, 2, 0, 1, &["forest"]);
    let wood = stock(&game.observation, 0, "wood");
    let take = game.observation["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == "forest")
        .unwrap()["accumulation"]["wood"]
        .as_u64()
        .unwrap();
    let previous_trace = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .len();
    game.place("forest");
    drive_until(&mut game, &[], |view| {
        settled(view)
            || view["timing"]["choices"]
                .as_array()
                .is_some_and(|choices| choices.iter().any(|choice| choice["source_card"] == target))
    });
    assert!(
        settled(&game.observation),
        "the face-down Woodcutter still offered an effect"
    );
    assert_eq!(stock(&game.observation, 0, "wood"), wood + take);
    assert!(
        game.observation["lifecycle_trace"].as_array().unwrap()[previous_trace..]
            .iter()
            .all(|event| { event["result"]["source"]["source"]["source"]["card"] != target }),
        "the face-down Woodcutter still produced an effect"
    );

    turn(&mut game, 3, 0, 0, &["p5_occupation_or_family_growth"]);
    assert_eq!(
        game.observation["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    game.place("p5_occupation_or_family_growth");
    play_to_body(&mut game, 0, &next, 2, "third-physical-occupation");
    drive_until(&mut game, &[], settled);
    assert_eq!(
        game.observation["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        game.observation["cards"]["face_down_occupations"],
        json!([target])
    );
    assert_replay(&mut game);
}
