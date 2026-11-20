#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const COFFEE_HOUSE: &str = "105013";
const FILLER_SPACES: &[&str] = &[
    "grain_seeds",
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
    "p5_wood_4",
    "p5_clay_3",
];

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
            actions.iter().find(|action| {
                action["type"] == "place"
                    && FILLER_SPACES.contains(&action["space"].as_str().unwrap())
                    && !(game.observation["round"].as_u64().unwrap() <= 2
                        && ["p5_reed_stone_wood", "clay_pit"]
                            .contains(&action["space"].as_str().unwrap()))
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Coffee House route stopped in round {} at player {}",
                game.observation["round"], game.observation["decision_player"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Coffee House route exceeded its continuation bound");
}

fn turn(game: &mut Game, round: u8, player: usize, used: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == player
            && view["pending"].is_null()
            && view["lifecycle"].is_null()
            && view["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|location| !location.is_null())
                .count()
                == used
    });
}

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn place(game: &mut Game, player: usize, worker: usize, space: &str) {
    game.apply(json!({"type":"place","player":player,"worker":worker,"space":space}));
    game.settle();
}

fn assert_replay(game: &mut Game) {
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Coffee House public replay changed the observation"
    );
}

fn assert_only_worker(game: &Game, player: usize, worker: usize) {
    let placements: Vec<_> = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["type"] == "place")
        .collect();
    assert!(!placements.is_empty());
    assert!(
        placements
            .iter()
            .all(|action| { action["player"] == player && action["worker"] == worker })
    );
}

fn assert_undo(game: &mut Game, player: usize, before: &Value, before_record: &Value, id: &str) {
    game.cli_apply_for(
        player,
        &["undo", "--player", &player.to_string(), "--id", id],
    );
    for field in ["players", "cards", "spaces", "trace", "lifecycle_trace"] {
        assert!(
            game.observation[field] == before[field],
            "Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == *before_record,
        "Undo changed the record"
    );
    game.restart();
    assert_replay(game);
}

#[test]
fn coffee_house_normal_e_o_deal_pays_self_and_foreign_visitors_and_preserves_earned_worker_priority()
 {
    let mut game = Game::new_with_decks_and_starting_player(2, "e,o", 1);
    let owner = game.request(json!({"id":"coffee-owner-hand","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    assert!(
        owner["result"]["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(COFFEE_HOUSE))
    );
    for (round, worker, space) in [
        (1, 0, "p5_reed_stone_wood"),
        (1, 1, "clay_pit"),
        (2, 0, "p5_reed_stone_wood"),
    ] {
        turn(&mut game, round, 0, worker);
        place(&mut game, 0, worker, space);
    }
    turn(&mut game, 2, 0, 1);
    assert_eq!(stock(&game.observation, 0, "wood"), 2);
    assert_eq!(stock(&game.observation, 0, "clay"), 1);
    assert_eq!(stock(&game.observation, 0, "stone"), 2);
    game.place("starting_player");
    game.choose_card(COFFEE_HOUSE);
    game.settle();
    assert!(game.owned(COFFEE_HOUSE));
    assert_eq!(stock(&game.observation, 0, "wood"), 1);
    assert_eq!(stock(&game.observation, 0, "clay"), 0);
    assert_eq!(stock(&game.observation, 0, "stone"), 0);
    let source = game.observation["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == "coffee_house")
        .unwrap()["source"]["source"]
        .clone();
    assert_eq!(source["owner"], 0);
    assert_eq!(source["card"], COFFEE_HOUSE);
    assert!(source["activation_event_id"].is_u64());
    game.restart();

    turn(&mut game, 3, 0, 0);
    let before_self = game.observation.clone();
    let before_self_record = game.cli(&["record"]);
    let visit_self = [
        "place",
        "--player",
        "0",
        "--worker",
        "1",
        "--space",
        "coffee_house",
        "--id",
        "coffee-cli-self-visit",
    ];
    game.cli_apply_for(0, &visit_self);
    let selected = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, &visit_self);
    assert!(
        fs::read(&game.save).unwrap() == selected,
        "visit retry changed the save"
    );
    game.settle();
    assert_eq!(
        stock(&game.observation, 0, "food"),
        stock(&before_self, 0, "food") + 2
    );
    let self_visit = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["stage"] == "action_use_end"
                && event["actor"] == 0
                && event["space"] == "coffee_house"
        })
        .unwrap();
    assert_eq!(
        self_visit["action_use"]["card_space_visit"]["source"],
        source
    );
    assert_eq!(
        self_visit["action_use"]["card_space_visit"]["visitor"],
        json!({"kind":"family","index":1})
    );
    game.restart();
    assert_replay(&mut game);
    assert_undo(
        &mut game,
        0,
        &before_self,
        &before_self_record,
        "coffee-cli-undo-self",
    );
    game.cli_apply_for(
        0,
        &[
            "place",
            "--player",
            "0",
            "--worker",
            "1",
            "--space",
            "coffee_house",
            "--id",
            "coffee-cli-self-again",
        ],
    );
    game.settle();
    assert_eq!(
        stock(&game.observation, 0, "food"),
        stock(&before_self, 0, "food") + 2
    );

    turn(&mut game, 4, 0, 0);
    assert_only_worker(&game, 0, 1);
    game.restart();
    place(&mut game, 0, 1, "forest");
    assert_eq!(game.observation["current_player"], 0);
    assert_only_worker(&game, 0, 0);
    place(&mut game, 0, 0, "day_laborer");
    turn(&mut game, 4, 1, 0);
    let before_foreign = game.observation.clone();
    let foreign = [
        "place",
        "--player",
        "1",
        "--worker",
        "1",
        "--space",
        "coffee_house",
        "--id",
        "coffee-cli-foreign-visit",
    ];
    game.cli_apply_for(1, &foreign);
    let placed = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(1, &foreign);
    assert!(
        fs::read(&game.save).unwrap() == placed,
        "foreign visit retry changed the save"
    );
    game.settle();
    assert_eq!(
        stock(&game.observation, 0, "food"),
        stock(&before_foreign, 0, "food") + 1
    );
    assert_eq!(
        stock(&game.observation, 1, "food"),
        stock(&before_foreign, 1, "food") + 1
    );
    let foreign_visit = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| {
            event["stage"] == "action_use_end"
                && event["actor"] == 1
                && event["space"] == "coffee_house"
        })
        .unwrap();
    assert_eq!(
        foreign_visit["action_use"]["card_space_visit"]["source"],
        source
    );
    assert_eq!(
        foreign_visit["action_use"]["card_space_visit"]["visitor"],
        json!({"kind":"family","index":1})
    );
    game.restart();
    assert_replay(&mut game);

    turn(&mut game, 5, 1, 0);
    assert_eq!(game.observation["starting_player"], 0);
    assert_only_worker(&game, 1, 1);
    let before_early = game.observation.clone();
    let before_early_record = game.cli(&["record"]);
    let decline = [
        "decline-coffee-priority",
        "--player",
        "1",
        "--id",
        "coffee-cli-decline-priority",
    ];
    let saved = fs::read(&game.save).unwrap();
    let wrong_decline = game.request(json!({
        "id":"coffee-cli-wrong-player-decline","method":"apply","viewer":0,
        "command":{"type":"decline_coffee_priority","player":0}
    }));
    assert_eq!(wrong_decline["ok"], false);
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "wrong player decline changed the save"
    );
    game.cli_apply_for(1, &decline);
    assert_eq!(game.observation["current_player"], 0);
    assert!(
        game.observation["players"][1]["workers"]
            .as_array()
            .unwrap()
            .iter()
            .all(Value::is_null)
    );
    let declined = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(1, &decline);
    assert!(
        fs::read(&game.save).unwrap() == declined,
        "decline retry changed the save"
    );
    let stale_decline = game.request(json!({
        "id":"coffee-cli-stale-decline","method":"apply","viewer":1,
        "command":{"type":"decline_coffee_priority","player":1}
    }));
    assert_eq!(stale_decline["ok"], false);
    assert!(
        fs::read(&game.save).unwrap() == declined,
        "stale decline changed the save"
    );
    game.restart();
    assert_replay(&mut game);
    assert_undo(
        &mut game,
        1,
        &before_early,
        &before_early_record,
        "coffee-cli-undo-decline",
    );
    assert_only_worker(&game, 1, 1);
    let saved = fs::read(&game.save).unwrap();
    let reject = game.request(json!({"id":"coffee-cli-wrong-worker","method":"apply","viewer":1,"command":{"type":"place","player":1,"worker":0,"space":"forest"}}));
    assert_eq!(reject["ok"], false);
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "wrong worker changed the save"
    );
    let early = [
        "place",
        "--player",
        "1",
        "--worker",
        "1",
        "--space",
        "forest",
        "--id",
        "coffee-cli-foreign-priority",
    ];
    game.cli_apply_for(1, &early);
    let entered = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(1, &early);
    assert!(
        fs::read(&game.save).unwrap() == entered,
        "early placement retry changed the save"
    );
    game.settle();
    assert_eq!(game.observation["current_player"], 0);
    assert_eq!(game.observation["players"][1]["workers"][1], "forest");
    game.restart();
    assert_replay(&mut game);
    assert_undo(
        &mut game,
        1,
        &before_early,
        &before_early_record,
        "coffee-cli-undo-priority",
    );
    assert_only_worker(&game, 1, 1);
    game.cli_apply_for(
        1,
        &[
            "place",
            "--player",
            "1",
            "--worker",
            "1",
            "--space",
            "forest",
            "--id",
            "coffee-cli-priority-again",
        ],
    );
    game.settle();
    assert_eq!(game.observation["current_player"], 0);
    game.restart();
    assert_replay(&mut game);
}
