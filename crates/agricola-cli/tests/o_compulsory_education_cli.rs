#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const EDUCATION: &str = "105019";
const ACROBAT: &str = "101269";
const FILLER: &[&str] = &[
    "grain_seeds",
    "clay_pit",
    "p5_reed_stone_wood",
    "p5_wood_4",
    "p5_clay_3",
    "p5_build_room_or_traveling_players",
    "forest",
    "reed_bank",
    "day_laborer",
    "fishing",
];

fn reserved(round: u64) -> [&'static str; 2] {
    match round {
        1 => ["occupation", "starting_player"],
        2 => ["forest", "reed_bank"],
        3 => ["forest", "build_rooms_or_stables"],
        _ => ["day_laborer", "fishing"],
    }
}

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..1800 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = [
            "advance",
            "finish_timing",
            "choose_effect",
            "finish_action",
            "choose_traveling_players",
        ]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .or_else(|| {
            actions
                .iter()
                .filter(|action| action["type"] == "feed")
                .max_by_key(|action| action["food"].as_u64().unwrap())
        })
        .or_else(|| {
            let reserved = reserved(game.observation["round"].as_u64().unwrap());
            actions.iter().find(|action| {
                action["type"] == "place"
                    && action["player"] != 0
                    && FILLER.contains(&action["space"].as_str().unwrap())
                    && !reserved.contains(&action["space"].as_str().unwrap())
                    && !(game.observation["round"] == 1 && action["space"] == "reed_bank")
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Education route stopped at round {} player {}: pending={}, timing={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["timing"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Education continuation exceeded its bound");
}

fn turn(game: &mut Game, round: u8, used: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == 0
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
            && view["players"][0]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|space| !space.is_null())
                .count()
                == used
    });
}

fn food(view: &Value) -> u64 {
    view["players"][0]["inventory"]["food"]
        .as_u64()
        .unwrap_or(0)
}

fn education_offer(view: &Value) -> Option<Value> {
    view["timing"]["choices"]
        .as_array()?
        .iter()
        .find(|choice| choice["source_card"] == EDUCATION)
        .cloned()
}

fn card_choices(view: &Value) -> Vec<Value> {
    view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["type"] == "choose_card")
        .cloned()
        .collect()
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Education public replay changed the observation"
    );
}

fn assert_undo(game: &mut Game, before: &Value, record: &Value, suffix: &str) {
    game.cli_apply_for(0, &["undo", "--player", "0", "--id", suffix]);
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
            "Education Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == *record,
        "Education Undo changed the public record"
    );
}

fn grow(game: &mut Game) -> Value {
    game.place("family_growth_then_minor");
    drive_until(game, |view| education_offer(view).is_some());
    assert_eq!(
        game.observation["players"][0]["workers"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let offer = education_offer(&game.observation).unwrap();
    assert_eq!(offer["execution"], "optional");
    assert_eq!(game.observation["timing"]["boundary"], "after");
    assert_eq!(
        game.observation["timing"]["operation"]["target"],
        "family-growth"
    );
    assert_eq!(
        offer["effect"],
        json!({"kind":"grant_action", "action":{
            "kind":"play_card", "occupation_food_cost":1, "allow_occupation":true, "allow_minor":false
        }})
    );
    assert!(
        card_choices(&game.observation).is_empty(),
        "minor opened before the growth effect"
    );
    offer
}

#[test]
fn compulsory_education_normal_deal_finishes_paid_occupation_before_the_growth_minor() {
    let mut game = Game::new_with_decks(502, "k,o");
    let own = game.request(json!({"id":"education-own-hand", "method":"observe", "player":0}));
    assert_eq!(own["ok"], true);
    for card in [EDUCATION, ACROBAT] {
        assert!(
            own["result"]["cards"]["hand"]
                .as_array()
                .unwrap()
                .contains(&json!(card)),
            "normal K/O deal lacks required card {card}"
        );
    }
    turn(&mut game, 1, 0);
    game.place("occupation");
    game.choose_card(ACROBAT);
    game.settle();
    assert!(game.owned(ACROBAT));
    turn(&mut game, 1, 1);
    game.place("starting_player");
    game.choose_card(EDUCATION);
    game.settle();
    assert!(game.owned(EDUCATION));
    for (round, used, space) in [(2, 0, "forest"), (2, 1, "reed_bank"), (3, 0, "forest")] {
        turn(&mut game, round, used);
        game.place(space);
    }
    turn(&mut game, 3, 1);
    game.place("build_rooms_or_stables");
    let room = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_farm"
                && action["plan"]["type"] == "build"
                && action["plan"]["rooms"]
                    .as_array()
                    .is_some_and(|rooms| rooms.len() == 1)
                && action["plan"]["stables"]
                    .as_array()
                    .is_some_and(Vec::is_empty)
        })
        .expect("ordinary wood and reed pay for one room")
        .clone();
    game.apply(room);
    game.settle();
    let growth_round = (4..=7)
        .find(|&round| {
            turn(&mut game, round, 0);
            if game.observation["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| {
                    action["type"] == "place" && action["space"] == "family_growth_then_minor"
                })
            {
                true
            } else {
                game.place("day_laborer");
                turn(&mut game, round, 1);
                game.place("fishing");
                false
            }
        })
        .expect("stage-two growth must reveal by round seven");
    assert!((5..=7).contains(&growth_round));
    let before = game.observation.clone();
    let record = game.cli(&["record"]);
    let offer = grow(&mut game);
    let before_fee = food(&game.observation);
    assert!(before_fee >= 1);
    let key = offer["key"].to_string();
    let choose = [
        "choose-effect",
        "--player",
        "0",
        "--key",
        &key,
        "--id",
        "education-cli-open",
    ];
    game.restart();
    game.cli_apply_for(0, &choose);
    let accepted = fs::read(&game.save).unwrap();
    game.cli_apply_for(0, &choose);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "Education option retry changed save"
    );
    game.restart();
    drive_until(&mut game, |view| !card_choices(view).is_empty());
    let catalog = game.cli(&["catalog"]);
    let occupation_ids: Vec<_> = catalog
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card["kind"] == "occupation")
        .map(|card| card["id"].clone())
        .collect();
    let minor_ids: Vec<_> = catalog
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card["kind"] == "minor_improvement")
        .map(|card| card["id"].clone())
        .collect();
    let occupations = card_choices(&game.observation);
    assert!(
        occupations
            .iter()
            .all(|command| occupation_ids.contains(&command["card"])),
        "Education grant leaked minor choices"
    );
    let selected = occupations
        .iter()
        .find(|command| command["card"] != "101291")
        .expect("an ordinary occupation remains")
        .clone();
    let selected_id = selected["card"].clone();
    let selected_string = selected_id.as_str().unwrap();
    let serialized_cost = selected["cost"].to_string();
    let play = [
        "choose-card",
        "--player",
        "0",
        "--card",
        selected_string,
        "--cost",
        &serialized_cost,
        "--id",
        "education-cli-occupation",
    ];
    game.cli_apply_for(0, &play);
    let chosen = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, &play);
    assert!(
        fs::read(&game.save).unwrap() == chosen,
        "occupation retry changed save"
    );
    drive_until(&mut game, |view| !card_choices(view).is_empty());
    assert!(game.owned(selected_string));
    assert_eq!(food(&game.observation), before_fee - 1);
    let occupation_bodies: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == selected_id)
        .collect();
    assert_eq!(occupation_bodies.len(), 1);
    assert_eq!(occupation_bodies[0]["card"]["payment"], json!({"food":1}));
    let minors = card_choices(&game.observation);
    assert!(
        minors
            .iter()
            .all(|command| minor_ids.contains(&command["card"])),
        "growth did not resume its minor-only opportunity"
    );
    let minor = minors[0].clone();
    let minor_id = minor["card"].clone();
    game.restart();
    game.apply(minor);
    game.settle();
    assert!(game.owned(minor_id.as_str().unwrap()));
    let card_bodies: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body")
        .collect();
    let occupation_index = card_bodies
        .iter()
        .position(|event| event["card"]["card"] == selected_id)
        .unwrap();
    let minor_index = card_bodies
        .iter()
        .position(|event| event["card"]["card"] == minor_id)
        .unwrap();
    assert!(occupation_index < minor_index);
    game.restart();
    assert_replay(&mut game);
    assert_undo(&mut game, &before, &record, "education-cli-undo-paid");
    let before_decline = food(&game.observation);
    grow(&mut game);
    game.cli_apply_for(
        0,
        &[
            "finish-timing",
            "--player",
            "0",
            "--id",
            "education-cli-decline",
        ],
    );
    drive_until(&mut game, |view| !card_choices(view).is_empty());
    assert_eq!(food(&game.observation), before_decline);
    assert!(
        card_choices(&game.observation)
            .iter()
            .all(|command| minor_ids.contains(&command["card"]))
    );
    assert!(!game.owned(selected_string));
    game.cli_apply_for(
        0,
        &[
            "finish-action",
            "--player",
            "0",
            "--id",
            "education-cli-skip-minor",
        ],
    );
    game.settle();
    game.restart();
    assert_replay(&mut game);
    assert_undo(&mut game, &before, &record, "education-cli-undo-decline");
}
