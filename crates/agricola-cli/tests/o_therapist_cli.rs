#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, CardKind, Deck, Prerequisite};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const THERAPIST: &str = "105003";

fn ordinary_occupations(hand: &[CardId]) -> Vec<CardId> {
    hand.iter()
        .filter_map(|&id| cards::card(id).ok())
        .filter(|card| {
            card.kind == CardKind::Occupation
                && card.additional_play_cost.is_empty()
                && card.self_before_payment_receipt.is_empty()
                && card.abilities.is_empty()
                && card.prerequisite == Prerequisite::None
        })
        .map(|card| card.id)
        .collect()
}

fn plain_occupations(hand: &[CardId]) -> Vec<String> {
    ordinary_occupations(hand)
        .into_iter()
        .filter(|&card| cards::on_play(card, 1).is_ok_and(|effects| effects.is_empty()))
        .map(|card| card.to_string())
        .collect()
}

fn simple_occupations(hand: &[CardId]) -> Vec<String> {
    fn goods_only(goods: &agricola_core::Inventory) -> bool {
        ![
            agricola_core::Good::Sheep,
            agricola_core::Good::Boar,
            agricola_core::Good::Cattle,
        ]
        .iter()
        .any(|good| goods.contains_key(good))
    }
    ordinary_occupations(hand)
        .into_iter()
        .filter(|&card| {
            cards::on_play(card, 1).is_ok_and(|effects| {
                effects.iter().all(|effect| match effect {
                    cards::Effect::Receive { goods, .. } => goods_only(goods),
                    cards::Effect::ScheduleReceive {
                        goods,
                        resolution: cards::ReservationResolution::Receive,
                        ..
                    } => goods_only(goods),
                    cards::Effect::ChooseReceive { options, .. } => options.iter().all(goods_only),
                    _ => false,
                })
            })
        })
        .map(|card| card.to_string())
        .collect()
}

fn normal_deal() -> (u64, String, [String; 2]) {
    (0..256)
        .find_map(|seed| {
            let game = agricola_core::Game::with_decks(seed, 0, vec![Deck::E, Deck::O]).unwrap();
            let hands = game.initial_setup_snapshot().unwrap().hands;
            if !hands[0].contains(&CardId::try_from(105003).unwrap()) {
                return None;
            }
            let own_plain = plain_occupations(&hands[0]);
            let foreign_plain = plain_occupations(&hands[1]);
            (!own_plain.is_empty() && foreign_plain.len() >= 2).then(|| {
                (
                    seed,
                    own_plain[0].clone(),
                    [foreign_plain[0].clone(), foreign_plain[1].clone()],
                )
            })
        })
        .expect("normal E/Ö hands must provide Therapist and ordinary occupations")
}

fn exhaustible_normal_deal() -> (u64, Vec<String>) {
    (0..16_384)
        .find_map(|seed| {
            let game = agricola_core::Game::with_decks(seed, 0, vec![Deck::E, Deck::O]).unwrap();
            let hands = game.initial_setup_snapshot().unwrap().hands;
            if !hands[0].contains(&CardId::try_from(105003).unwrap()) {
                return None;
            }
            let mut occupations = simple_occupations(&hands[1]);
            let plain = plain_occupations(&hands[1]);
            if occupations.len() != 7 || plain.is_empty() {
                return None;
            }
            let final_index = occupations.iter().position(|card| *card == plain[0]).unwrap();
            occupations.swap(final_index, 6);
            Some((seed, occupations))
        })
        .expect(
            "an ordinary E/Ö deal must allow the other player to exhaust seven ordinary occupations",
        )
}

fn food(view: &Value, player: usize) -> u64 {
    view["players"][player]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0)
}

fn choices(view: &Value) -> &[Value] {
    view["legal_actions"].as_array().unwrap()
}

fn offer(view: &Value) -> Option<Value> {
    view["timing"]["choices"]
        .as_array()?
        .iter()
        .find(|choice| choice["source_card"] == THERAPIST)
        .cloned()
}

fn continue_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..240 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let command = [
            "advance",
            "finish_timing",
            "choose_effect",
            "finish_action",
            "choose_immediate_card_effect",
        ]
        .iter()
        .find_map(|kind| {
            choices(&game.observation)
                .iter()
                .find(|a| a["type"] == *kind)
        })
        .unwrap_or_else(|| {
            panic!(
                "Therapist continuation stopped: pending={}, timing={}, lifecycle={}",
                game.observation["pending"],
                game.observation["timing"],
                game.observation["lifecycle"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Therapist continuation exceeded its bound");
}

fn finish(game: &mut Game) {
    continue_until(game, |view| {
        view["pending"].is_null() && view["lifecycle"].is_null()
    });
}

fn choose(game: &mut Game, player: usize, card: &str, id: &str) {
    game.cli_apply_for(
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

fn play_to_offer(game: &mut Game, id: &str) -> Value {
    game.place("occupation");
    choose(game, 0, THERAPIST, id);
    continue_until(game, |view| offer(view).is_some());
    let offered = offer(&game.observation).unwrap();
    assert_eq!(offered["execution"], "optional");
    assert_eq!(game.observation["timing"]["boundary"], "after");
    assert_eq!(game.observation["decision_player"], 0);
    offered
}

fn accept(game: &mut Game, offered: &Value, id: &str) {
    let key = offered["key"].to_string();
    game.cli_apply_for(
        0,
        &["choose-effect", "--player", "0", "--key", &key, "--id", id],
    );
}

fn decline(game: &mut Game) {
    game.apply(json!({"type":"finish_timing","player":0}));
    finish(game);
}

fn bodies(view: &Value, player: usize) -> Vec<&Value> {
    view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["actor"] == player)
        .collect()
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "public replay changed the Therapist observation"
    );
}

fn next_foreign_turn(game: &mut Game, round: usize) {
    const FILLER: &[&str] = &[
        "grain_seeds",
        "forest",
        "clay_pit",
        "reed_bank",
        "p5_reed_stone_wood",
        "p5_wood_4",
        "p5_clay_3",
        "p5_build_room_or_traveling_players",
    ];
    for _ in 0..1600 {
        game.observe_decision();
        let view = &game.observation;
        if view["round"] == round
            && view["current_player"] == 1
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
            && view["players"][1]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .all(Value::is_null)
        {
            return;
        }
        let actions = choices(view);
        let command = [
            "advance",
            "finish_timing",
            "choose_effect",
            "finish_action",
            "choose_traveling_players",
        ]
        .iter()
        .find_map(|kind| actions.iter().find(|a| a["type"] == *kind))
        .or_else(|| {
            actions
                .iter()
                .filter(|a| a["type"] == "feed")
                .max_by_key(|a| a["food"].as_u64().unwrap())
        })
        .or_else(|| {
            actions
                .iter()
                .find(|a| a["type"] == "place" && a["player"] == 1 && a["space"] == "day_laborer")
        })
        .or_else(|| {
            actions
                .iter()
                .find(|a| a["type"] == "place" && a["player"] == 0 && a["space"] == "fishing")
        })
        .or_else(|| {
            actions
                .iter()
                .find(|a| a["type"] == "place" && FILLER.contains(&a["space"].as_str().unwrap()))
        })
        .unwrap_or_else(|| {
            panic!(
                "normal occupation route stopped in round {} at seat {}",
                view["round"], view["decision_player"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("normal occupation route did not reach round {round}");
}

#[test]
fn therapist_normal_deal_optional_two_food_extra_occupation_is_free_and_the_whole_turn_can_undo() {
    let (seed, extra, _) = normal_deal();
    let mut game = Game::new_with_decks(seed, "e,o");
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let offered = play_to_offer(&mut game, "therapist-cli-own-play");
    assert_eq!(food(&game.observation, 0), 2);
    accept(&mut game, &offered, "therapist-cli-extra-offer");
    let accepted = fs::read(&game.save).unwrap();
    game.restart();
    accept(&mut game, &offered, "therapist-cli-extra-offer");
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "option retry changed the save"
    );
    continue_until(&mut game, |view| {
        choices(view)
            .iter()
            .any(|a| a["type"] == "choose_card" && a["card"] == extra)
    });
    assert_eq!(food(&game.observation, 0), 0);
    let work_turn = game.observation["pending"]["work_turn_event_id"].clone();
    choose(&mut game, 0, &extra, "therapist-cli-extra-card");
    game.restart();
    finish(&mut game);
    assert_eq!(food(&game.observation, 0), 0);
    let own = game.request(json!({"id":"therapist-extra-own-view","method":"observe","player":0}));
    assert_eq!(own["ok"], true);
    assert_eq!(
        own["result"]["cards"]["owned"][0].as_array().unwrap().len(),
        2
    );
    for card in [THERAPIST, &extra] {
        assert!(
            own["result"]["cards"]["owned"][0]
                .as_array()
                .unwrap()
                .contains(&json!(card))
        );
    }
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|worker| !worker.is_null())
            .count(),
        1
    );
    let played = bodies(&game.observation, 0);
    assert_eq!(played.len(), 2);
    assert!(
        played
            .iter()
            .all(|event| event["work_turn"]["event_id"] == work_turn)
    );
    assert!(
        played
            .iter()
            .all(|event| event["card"]["payment"] == json!({}))
    );
    assert_replay(&mut game);
    game.cli_apply_for(
        0,
        &["undo", "--player", "0", "--id", "therapist-cli-extra-undo"],
    );
    for field in [
        "players",
        "cards",
        "spaces",
        "trace",
        "lifecycle_trace",
        "pending",
        "timing",
    ] {
        assert!(
            game.observation[field] == before[field],
            "extra occupation Undo changed {field}"
        );
    }
    assert_eq!(game.cli(&["record"]), before_record);
    game.restart();
    assert_replay(&mut game);
    play_to_offer(&mut game, "therapist-cli-declined-own-play");
    decline(&mut game);
    assert_eq!(food(&game.observation, 0), 2);
    assert_eq!(bodies(&game.observation, 0).len(), 1);
    assert_replay(&mut game);
}

#[test]
fn therapist_normal_deal_foreign_choice_transfers_before_payment_and_survives_restart_retry_replay()
{
    let (seed, _, [original, replacement]) = normal_deal();
    let mut game = Game::new_with_decks(seed, "e,o");
    play_to_offer(&mut game, "therapist-cli-own-play");
    decline(&mut game);
    assert_eq!(game.observation["current_player"], 1);
    game.place("p5_occupation_or_family_growth");
    choose(&mut game, 1, &original, "therapist-cli-foreign-original");
    continue_until(&mut game, |view| offer(view).is_some());
    let offered = offer(&game.observation).unwrap();
    assert_eq!(game.observation["decision_player"], 0);
    assert_eq!(game.observation["timing"]["boundary"], "before");
    assert_eq!(offered["effect"]["kind"], "replace_occupation");
    assert_eq!(food(&game.observation, 0), 2);
    assert_eq!(food(&game.observation, 1), 3);
    let action = game.observation["pending"]["action_event_id"].clone();
    let work_turn = game.observation["pending"]["work_turn_event_id"].clone();
    let event = game.observation["timing"]["operation"]["event_id"].clone();
    accept(&mut game, &offered, "therapist-cli-foreign-offer");
    continue_until(&mut game, |view| {
        view["decision_player"] == 1 && choices(view).iter().any(|a| a["type"] == "choose_card")
    });
    assert_eq!(food(&game.observation, 0), 1);
    assert_eq!(food(&game.observation, 1), 4);
    assert!(
        choices(&game.observation)
            .iter()
            .all(|a| a["type"] != "undo")
    );
    assert!(
        choices(&game.observation)
            .iter()
            .filter(|a| a["type"] == "choose_card")
            .all(|a| a["player"] == 1 && a["card"] != original)
    );
    assert!(
        choices(&game.observation)
            .iter()
            .any(|a| a["type"] == "choose_card" && a["card"] == replacement)
    );
    let private_before = fs::read(&game.save).unwrap();
    for (id, player, card) in [
        ("therapist-cannot-keep-original", 1, &original),
        ("therapist-owner-cannot-select", 0, &replacement),
    ] {
        let rejected = game.request(json!({"id":id,"method":"apply","command":{
            "type":"choose_card","player":player,"card":card,"cost":{"kind":"resources"}
        },"viewer":player}));
        assert_eq!(rejected["ok"], false);
        assert!(
            fs::read(&game.save).unwrap() == private_before,
            "rejected command changed the save"
        );
    }
    for player in [0, 1] {
        let rejected = game.request(json!({"id":format!("therapist-forbidden-undo-{player}"),"method":"apply","command":{"type":"undo","player":player},"viewer":player}));
        assert_eq!(rejected["ok"], false);
        assert!(
            fs::read(&game.save).unwrap() == private_before,
            "rejected command changed the save"
        );
    }
    let owner = game
        .request(json!({"id":"therapist-replacement-owner-view","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    assert!(
        owner["result"]["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["type"] != "choose_card")
    );
    assert!(
        !owner["result"]["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(replacement))
    );
    game.restart();
    assert_replay(&mut game);
    choose(&mut game, 1, &replacement, "therapist-cli-foreign-final");
    let selected = fs::read(&game.save).unwrap();
    game.restart();
    choose(&mut game, 1, &replacement, "therapist-cli-foreign-final");
    assert!(
        fs::read(&game.save).unwrap() == selected,
        "replacement retry changed the save"
    );
    finish(&mut game);
    assert_eq!(food(&game.observation, 0), 1);
    assert_eq!(food(&game.observation, 1), 3);
    let played = bodies(&game.observation, 1);
    assert_eq!(played.len(), 1);
    assert_eq!(played[0]["card"]["card"], replacement);
    assert_eq!(played[0]["card"]["payment"], json!({"food":1}));
    assert_eq!(played[0]["operation"]["event_id"], event);
    assert_eq!(played[0]["operation"]["parent_event_id"], action);
    assert_eq!(played[0]["work_turn"]["event_id"], work_turn);
    let actor =
        game.request(json!({"id":"therapist-final-actor-view","method":"observe","player":1}));
    assert_eq!(actor["ok"], true);
    assert!(
        actor["result"]["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(original))
    );
    assert!(
        !actor["result"]["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(replacement))
    );
    assert_eq!(actor["result"]["cards"]["owned"][1], json!([replacement]));
    let replaced: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["boundary"].is_null() && entry["result"]["type"] == "occupation_replacement"
        })
        .collect();
    assert_eq!(replaced.len(), 1);
    assert_eq!(replaced[0]["result"]["original"], original);
    assert_eq!(replaced[0]["result"]["selected"], replacement);
    assert_eq!(replaced[0]["result"]["source"]["trigger_event_id"], event);
    assert_eq!(
        replaced[0]["result"]["source"]["source"]["source"]["activation_event_id"],
        offered["source_activation_event_id"]
    );
    let record = game.cli(&["record"]);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["command"]["type"] == "choose_card"
                && entry["command"]["card"] == replacement)
            .count(),
        1
    );
    game.restart();
    assert_replay(&mut game);
}

#[test]
fn therapist_normal_deal_keeps_the_last_occupation_and_the_gift_when_no_alternative_remains() {
    let (seed, occupations) = exhaustible_normal_deal();
    let mut game = Game::new_with_decks(seed, "e,o");
    play_to_offer(&mut game, "therapist-cli-last-own-play");
    decline(&mut game);
    for (index, original) in occupations.iter().enumerate() {
        let round = index + 1;
        next_foreign_turn(&mut game, round);
        game.place(if round == 1 {
            "p5_occupation_or_family_growth"
        } else {
            "occupation"
        });
        choose(
            &mut game,
            1,
            original,
            &format!("therapist-cli-last-play-{round}"),
        );
        continue_until(&mut game, |view| offer(view).is_some());
        if round < occupations.len() {
            decline(&mut game);
            continue;
        }
        let offered = offer(&game.observation).unwrap();
        let owner_food = food(&game.observation, 0);
        let actor_food = food(&game.observation, 1);
        assert!(owner_food >= 1);
        let event = game.observation["timing"]["operation"]["event_id"].clone();
        accept(&mut game, &offered, "therapist-cli-last-offer");
        continue_until(&mut game, |view| {
            choices(view).iter().any(|a| a["type"] == "choose_card")
        });
        assert_eq!(
            choices(&game.observation),
            &[json!({"type":"choose_card","player":1,"card":original,"cost":{"kind":"resources"}})]
        );
        assert_eq!(food(&game.observation, 0), owner_food - 1);
        assert_eq!(food(&game.observation, 1), actor_food + 1);
        game.restart();
        choose(&mut game, 1, original, "therapist-cli-last-keep");
        finish(&mut game);
        let final_bodies: Vec<_> = bodies(&game.observation, 1)
            .into_iter()
            .filter(|body| body["operation"]["event_id"] == event)
            .collect();
        assert_eq!(final_bodies.len(), 1);
        assert_eq!(final_bodies[0]["card"]["card"], *original);
        assert_eq!(final_bodies[0]["card"]["payment"], json!({"food":1}));
        assert_eq!(food(&game.observation, 0), owner_food - 1);
        assert_eq!(food(&game.observation, 1), actor_food);
        assert_eq!(
            game.observation["cards"]["owned"][1]
                .as_array()
                .unwrap()
                .len(),
            7
        );
        assert_replay(&mut game);
    }
}
