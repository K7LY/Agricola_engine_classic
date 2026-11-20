#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, CardKind, Deck, Prerequisite, Target};
use agricola_core::farm::{CellId, Farm};
use agricola_core::{Game as CoreGame, Inventory};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const PLAN: &str = "107024";
const FILLER: &[&str] = &[
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_wood_4",
    "p5_clay_3",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..1800 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(game.observation["round"].as_u64().unwrap() <= 3);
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
                        && action["player"] != 0
                        && FILLER.contains(&action["space"].as_str().unwrap())
                })
            })
            .unwrap_or_else(|| panic!("Five Year Plan route stopped: {}", game.observation))
            .clone();
        game.apply(command);
    }
    panic!("Five Year Plan route exceeded its three-round continuation bound");
}

fn turn(game: &mut Game, round: u8, used: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == 0
            && settled(view)
            && view["players"][0]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|worker| !worker.is_null())
                .count()
                == used
    });
}

fn normal_deal() -> (Game, String, Vec<String>) {
    let (seed, second, foreign_hand) = (0..4096)
        .find_map(|seed| {
            let core = CoreGame::with_decks(seed, 0, vec![Deck::I, Deck::Cz]).unwrap();
            let setup = core.initial_setup_snapshot().unwrap();
            (setup.hands[0].contains(&CardId::FiveYearPlan)
                && setup.hands[0].contains(&CardId::Fieldsman))
            .then_some(())?;
            let second = setup.hands[0].iter().find_map(|&id| {
                let card = cards::card(id).ok()?;
                (id != CardId::Fieldsman
                    && card.kind == CardKind::Occupation
                    && card.additional_play_cost.is_empty()
                    && card.self_before_payment_receipt.is_empty()
                    && card.modifiers.is_empty()
                    && card.prerequisite == Prerequisite::None
                    && card.abilities.iter().all(|ability| {
                        ![Target::CardPlay, Target::CropSow].contains(&ability.trigger.target)
                    })
                    && cards::on_play(id, 2).is_ok_and(|effects| effects.is_empty()))
                .then(|| id.to_string())
            })?;
            Some((
                seed,
                second,
                setup.hands[1].iter().map(ToString::to_string).collect(),
            ))
        })
        .expect("a bounded normal I/Cz deal has Five Year Plan, Fieldsman and a second occupation");
    let game = Game::new_with_decks(seed, "i,cz");
    assert_eq!(game.observation["decks"], json!(["cz", "i"]));
    for card in [
        PLAN.to_string(),
        CardId::Fieldsman.to_string(),
        second.clone(),
    ] {
        assert!(
            game.observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    (game, second, foreign_hand)
}

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][0]["inventory"][good].as_u64().unwrap_or(0)
}

fn farm(view: &Value) -> Farm {
    serde_json::from_value(view["players"][0]["farm"].clone()).unwrap()
}

fn retry(game: &mut Game, args: &[&str]) {
    game.cli_apply_for(0, args);
    let accepted = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, args);
    assert_eq!(
        fs::read(&game.save).unwrap(),
        accepted,
        "retry changed the save"
    );
    game.restart();
}

fn reject(game: &mut Game, viewer: usize, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let response =
        game.request(json!({"id":id,"method":"apply","viewer":viewer,"command":command}));
    assert_eq!(response["ok"], false, "{id} was unexpectedly accepted");
    assert_eq!(
        fs::read(&game.save).unwrap(),
        saved,
        "{id} changed the save"
    );
    game.restart();
}

fn assert_replay(game: &mut Game) {
    let live = game.cli_for(0, &["show"]);
    assert!(settled(&live));
    assert_eq!(
        canonical_replay_observation(game.cli_for(0, &["replay"])["observation"].clone()),
        canonical_replay_observation(live),
        "Five Year Plan public replay changed the owner observation"
    );
}

fn undo(game: &mut Game, before: &Value, record: &Value, id: &str) {
    retry(game, &["undo", "--player", "0", "--id", id]);
    let restored = game.cli_for(0, &["show"]);
    for field in [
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
        assert_eq!(restored[field], before[field], "Undo changed {field}");
    }
    assert_eq!(game.cli_for(0, &["record"]), *record);
    assert_replay(game);
}

fn choose_card(game: &mut Game, card: &str, id: &str) {
    retry(
        game,
        &["choose-card", "--player", "0", "--card", card, "--id", id],
    );
}

fn plow(game: &mut Game, cell: u8, id: &str) {
    game.place("plow_field");
    let plan = json!({"type":"plow","source":{"kind":"ordinary"},"cells":[cell]});
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| { action["type"] == "choose_farm" && action["plan"] == plan })
    );
    retry(
        game,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &plan.to_string(),
            "--id",
            id,
        ],
    );
}

fn effect(view: &Value, card: &str, ability: u8) -> Option<Value> {
    view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            ["choose_effect", "choose_effect_option"].contains(&action["type"].as_str().unwrap())
                && action["key"]["ability_index"] == ability
                && view["timing"]["choices"].as_array().is_some_and(|choices| {
                    choices.iter().any(|choice| {
                        choice["source_card"] == card && choice["key"] == action["key"]
                    })
                })
        })
        .cloned()
}

fn claim(game: &mut Game, suffix: &str, foreign_hand: &[String]) -> Value {
    let before = game.cli_for(0, &["show"]);
    game.place("starting_player");
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| { action["type"] == "choose_card" && action["card"] == PLAN })
    );
    choose_card(game, PLAN, &format!("plan-play-{suffix}"));
    drive_until(game, |view| effect(view, PLAN, 0).is_some());
    let choice = effect(&game.observation, PLAN, 0).unwrap();
    assert_eq!(
        choice["option"],
        json!({"kind":"farm_card_movement","movement":{"kind":"claim_field","cell":2}})
    );
    assert!(effect(&game.observation, PLAN, 1).is_none());
    let plays: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == PLAN)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({}));
    let activation = plays[0]["operation"]["event_id"].clone();
    assert_eq!(
        choice["key"],
        json!({"kind":"ability","instance_id":activation,"ability_index":0})
    );
    let observer = game.cli_for(1, &["show"]);
    assert_eq!(observer["cards"]["hand"], json!(foreign_hand));
    assert_eq!(observer["legal_actions"], json!([]));
    for private in game.observation["cards"]["hand"].as_array().unwrap() {
        assert!(
            !observer.to_string().contains(private.as_str().unwrap()),
            "another seat saw an unplayed owner card"
        );
    }
    reject(
        game,
        0,
        &format!("plan-must-claim-{suffix}"),
        json!({"type":"finish_timing","player":0}),
    );
    reject(
        game,
        0,
        &format!("plan-sow-before-claim-{suffix}"),
        json!({"type":"choose_effect","player":0,
        "key":{"kind":"ability","instance_id":activation,"ability_index":1}}),
    );
    let mut wrong_actor = choice.clone();
    wrong_actor["player"] = json!(1);
    reject(game, 1, &format!("plan-wrong-actor-{suffix}"), wrong_actor);
    for (label, cell) in [("room", 0), ("unplowed", 14), ("outside", 15)] {
        let mut invalid = choice.clone();
        invalid["option"]["movement"]["cell"] = json!(cell);
        reject(game, 0, &format!("plan-{label}-{suffix}"), invalid);
    }
    let mut malformed = choice.clone();
    malformed["option"]["movement"]["extra"] = json!(true);
    reject(game, 0, &format!("plan-malformed-{suffix}"), malformed);
    let choice_id = format!("plan-claim-{suffix}");
    retry(
        game,
        &[
            "choose-effect-option",
            "--player",
            "0",
            "--key",
            &choice["key"].to_string(),
            "--option",
            &choice["option"].to_string(),
            "--id",
            &choice_id,
        ],
    );
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert!(
        saved["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| { entry["id"] == choice_id && entry["command"] == choice })
    );
    drive_until(game, |view| {
        view["lifecycle"]["subject"]["type"] == "card_farm_movement"
            && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == PLAN
            && view["lifecycle"]["boundary"].is_null()
    });
    let body = game.observation["lifecycle"].clone();
    assert_eq!(body["operation"]["target"], "field-claim");
    assert_eq!(body["operation"]["parent_event_id"], activation);
    assert_eq!(
        body["subject"]["source"],
        json!({"key":choice["key"],"source":{"kind":"physical","source":{"card":PLAN,"owner":0,
        "activation_event_id":activation}},"trigger_event_id":activation})
    );
    assert_eq!(body["subject"]["movement"], choice["option"]["movement"]);
    assert_eq!(
        game.observation["players"][0]["farm"],
        before["players"][0]["farm"]
    );
    retry(
        game,
        &["advance", "--id", &format!("plan-claim-body-{suffix}")],
    );
    drive_until(game, |view| effect(view, PLAN, 1).is_some());
    let after = farm(&game.observation);
    assert_eq!(after.claimed_field(), Some(CellId::try_from(2_u8).unwrap()));
    assert_eq!(after.fields(), farm(&before).fields());
    assert_eq!(after.unused_cells(), farm(&before).unused_cells());
    assert_eq!(after.used_fence_pieces(), 0);
    assert_eq!(after.scoring_field_count(), 1);
    assert_eq!(after.score(&Inventory::new()).fields, -1);
    assert_eq!(farm(&before).score(&Inventory::new()).fields, 1);
    assert_eq!(
        game.observation["players"][0]["inventory"],
        before["players"][0]["inventory"]
    );
    assert_eq!(
        game.observation["players"][0]["farm"]["purpose_markers"],
        json!({"2":{"kind":"claimed_field"}})
    );
    let bodies: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "card_farm_movement"
                && event["result"]["source"]["source"]["source"]["card"] == PLAN
        })
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["operation"], body["operation"]);
    assert_eq!(bodies[0]["result"]["before"], before["players"][0]["farm"]);
    assert_eq!(
        bodies[0]["result"]["after"],
        game.observation["players"][0]["farm"]
    );
    reject(game, 0, &format!("plan-claim-completed-{suffix}"), choice);
    effect(&game.observation, PLAN, 1).unwrap()
}

fn assert_semantic_effect(
    game: &mut Game,
    card: &str,
    kind: &str,
    ability: u8,
    option: Option<Value>,
) {
    let record = game.cli_for(0, &["record"]);
    let commands: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == kind
                && entry["command"]["effect"]["source_card"] == card
                && entry["command"]["effect"]["ability_index"] == ability
        })
        .collect();
    assert_eq!(commands.len(), 1);
    let command = &commands[0]["command"];
    assert_eq!(
        command["effect"],
        json!({"kind":"ability","source_card":card,"ability_index":ability})
    );
    assert!(command.get("key").is_none());
    if let Some(option) = option {
        assert_eq!(command["option"], option);
    }
}

#[test]
fn five_year_plan_normal_i_cz_deal_claim_decline_undo_then_seed_payment_and_fieldsman_after_with_replay()
 {
    let (mut game, second, foreign_hand) = normal_deal();
    let fieldsman = CardId::Fieldsman.to_string();
    turn(&mut game, 1, 0);
    game.place("occupation");
    choose_card(&mut game, &fieldsman, "plan-first-occupation");
    turn(&mut game, 1, 1);
    plow(&mut game, 2, "plan-first-field");
    turn(&mut game, 2, 0);

    let prerequisite_before = game.cli_for(0, &["show"]);
    let prerequisite_record = game.cli_for(0, &["record"]);
    game.place("starting_player");
    assert!(
        !game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| { action["type"] == "choose_card" && action["card"] == PLAN })
    );
    reject(
        &mut game,
        0,
        "plan-one-occupation",
        json!({"type":"choose_card","player":0,"card":PLAN,"cost":{"kind":"resources"}}),
    );
    retry(
        &mut game,
        &[
            "finish-action",
            "--player",
            "0",
            "--id",
            "plan-prerequisite-decline",
        ],
    );
    drive_until(&mut game, settled);
    undo(
        &mut game,
        &prerequisite_before,
        &prerequisite_record,
        "plan-prerequisite-undo",
    );

    game.place("occupation");
    choose_card(&mut game, &second, "plan-second-occupation");
    turn(&mut game, 2, 1);
    game.place("grain_seeds");
    turn(&mut game, 3, 0);
    plow(&mut game, 3, "plan-second-field");
    turn(&mut game, 3, 1);
    assert!(game.owned(&fieldsman));
    assert!(game.owned(&second));
    assert_eq!(stock(&game.observation, "grain"), 1);
    let checkpoint = game.cli_for(0, &["show"]);
    let record = game.cli_for(0, &["record"]);

    claim(&mut game, "decline", &foreign_hand);
    retry(
        &mut game,
        &[
            "finish-timing",
            "--player",
            "0",
            "--id",
            "plan-decline-immediate-sow",
        ],
    );
    drive_until(&mut game, settled);
    let declined = game.cli_for(0, &["show"]);
    assert!(farm(&declined).crops().is_empty());
    assert_eq!(
        declined["players"][0]["inventory"],
        checkpoint["players"][0]["inventory"]
    );
    assert_semantic_effect(
        &mut game,
        PLAN,
        "choose_effect_option",
        0,
        Some(json!({"kind":"farm_card_movement","movement":{"kind":"claim_field","cell":2}})),
    );
    assert_replay(&mut game);
    undo(
        &mut game,
        &checkpoint,
        &record,
        "plan-undo-claim-and-decline",
    );

    let sow = claim(&mut game, "sow", &foreign_hand);
    retry(
        &mut game,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &sow["key"].to_string(),
            "--id",
            "plan-immediate-sow-grant",
        ],
    );
    drive_until(&mut game, |view| {
        view["pending"]["space"] == "farm_grant"
            && view["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["type"] == "choose_farm")
    });
    let plan =
        json!({"type":"sow","plantings":[{"site":{"kind":"farm_cell","cell":3},"crop":"grain"}]});
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| { action["type"] == "choose_farm" && action["plan"] == plan })
    );
    let mut invalid = json!({"type":"choose_farm","player":0,"plan":plan,"room_costs":[]});
    invalid["plan"]["plantings"][0]["site"]["cell"] = json!(2);
    reject(&mut game, 0, "plan-claimed-field-cannot-be-sown", invalid);
    retry(
        &mut game,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &plan.to_string(),
            "--id",
            "plan-sow-other-field",
        ],
    );
    drive_until(&mut game, |view| effect(view, &fieldsman, 0).is_some());
    assert_eq!(
        farm(&game.observation)
            .crops()
            .get(&agricola_core::Good::Grain),
        Some(&5)
    );
    assert_eq!(stock(&game.observation, "grain"), 0);
    let planted: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "farm_body" && event["farm"]["plan"] == plan)
        .collect();
    assert_eq!(planted.len(), 1);
    assert_eq!(planted[0]["farm"]["cost"], json!({"grain":1}));
    let sow_event = planted[0]["operation"]["event_id"].clone();
    let bonus = effect(&game.observation, &fieldsman, 0).unwrap();
    assert_eq!(
        game.observation["timing"]["operation"]["target"],
        "crop-sow"
    );
    assert_eq!(game.observation["timing"]["boundary"], "after");
    retry(
        &mut game,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &bonus["key"].to_string(),
            "--id",
            "plan-fieldsman-after",
        ],
    );
    drive_until(&mut game, |view| {
        view["lifecycle"]["subject"]["type"] == "crop_placement"
            && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == fieldsman
            && view["lifecycle"]["boundary"].is_null()
    });
    let bonus_body = game.observation["lifecycle"].clone();
    assert_eq!(bonus_body["operation"]["target"], "crop-place");
    assert_eq!(
        bonus_body["subject"]["source"]["trigger_event_id"],
        sow_event
    );
    assert_eq!(bonus_body["subject"]["source"]["key"], bonus["key"]);
    assert_eq!(bonus_body["subject"]["amount"], 2);
    assert_eq!(
        farm(&game.observation)
            .crops()
            .get(&agricola_core::Good::Grain),
        Some(&5)
    );
    retry(
        &mut game,
        &["advance", "--id", "plan-fieldsman-placement-body"],
    );
    drive_until(&mut game, settled);
    let after = game.cli_for(0, &["show"]);
    assert_eq!(
        farm(&after).crops().get(&agricola_core::Good::Grain),
        Some(&7)
    );
    assert_eq!(stock(&after, "grain"), 0);
    assert_eq!(
        farm(&after).claimed_field(),
        Some(CellId::try_from(2_u8).unwrap())
    );
    assert_eq!(farm(&after).empty_fields(), vec![]);
    let bonuses: Vec<_> = after["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["type"] == "crop_placement"
                && event["result"]["source"]["source"]["source"]["card"] == fieldsman
        })
        .collect();
    assert_eq!(bonuses.len(), 1);
    assert_eq!(bonuses[0]["operation"], bonus_body["operation"]);
    assert_semantic_effect(
        &mut game,
        PLAN,
        "choose_effect_option",
        0,
        Some(json!({"kind":"farm_card_movement","movement":{"kind":"claim_field","cell":2}})),
    );
    assert_semantic_effect(&mut game, PLAN, "choose_effect", 1, None);
    assert_semantic_effect(&mut game, &fieldsman, "choose_effect", 0, None);
    game.restart();
    assert_replay(&mut game);
    undo(&mut game, &checkpoint, &record, "plan-undo-claim-and-sow");
}
