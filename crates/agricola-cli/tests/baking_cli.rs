mod support;

use serde_json::{Value, json};
use std::fs;
use support::Game;

const RESOURCE_SPACES: &[&str] = &[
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

impl Game {
    fn drive_until(&mut self, plan: &[[&str; 2]], stop: impl Fn(&Value) -> bool) {
        for _ in 0..1800 {
            self.observe_decision();
            if stop(&self.observation) {
                return;
            }
            let actions = self.observation["legal_actions"].as_array().unwrap();
            let command = if let Some(advance) =
                actions.iter().find(|action| action["type"] == "advance")
            {
                advance.clone()
            } else if let Some(travel) = actions
                .iter()
                .find(|action| action["type"] == "choose_traveling_players")
            {
                travel.clone()
            } else if let Some(feed) = actions
                .iter()
                .filter(|action| action["type"] == "feed")
                .max_by_key(|action| action["food"].as_u64().unwrap())
            {
                feed.clone()
            } else if let Some(plow) = actions
                .iter()
                .find(|action| action["type"] == "choose_farm" && action["plan"]["type"] == "plow")
            {
                assert_eq!(self.observation["round"], 1);
                assert_eq!(plow["player"], 0);
                json!({"type":"choose_farm","room_costs":[],"player":0,"plan":{"type":"plow","source":{"kind":"ordinary"},"cells":[2]}})
            } else {
                let round = self.observation["round"].as_u64().unwrap() as usize;
                let desired = plan.get(round - 1).expect("round outside test plan");
                if self.observation["current_player"] == 0 {
                    actions
                        .iter()
                        .find(|action| {
                            action["type"] == "place"
                                && action["space"]
                                    == desired[action["worker"].as_u64().unwrap() as usize]
                        })
                        .expect("player zero planned placement is unavailable")
                        .clone()
                } else {
                    actions
                        .iter()
                        .find(|action| {
                            action["type"] == "place"
                                && RESOURCE_SPACES.contains(&action["space"].as_str().unwrap())
                                && !desired.contains(&action["space"].as_str().unwrap())
                        })
                        .expect("filler player has no legal resource space")
                        .clone()
                }
            };
            self.apply(command);
        }
        panic!("test route did not reach its destination");
    }
}

fn second_turn(observation: &Value, round: u8) -> bool {
    observation["round"] == round
        && observation["current_player"] == 0
        && observation["pending"].is_null()
        && observation["lifecycle"].is_null()
        && !observation["players"][0]["workers"][0].is_null()
        && observation["players"][0]["workers"][1].is_null()
}

fn inventory(observation: &Value, good: &str) -> u64 {
    observation["players"][0]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

const PLAN: [[&str; 2]; 4] = [
    ["p5_clay_3", "plow_field"],
    ["grain_seeds", "p5_reed_stone_wood"],
    ["grain_seeds", "major_or_minor"],
    ["grain_seeds", "sow_and_bake"],
];
const CLAY_OVEN: &str = "101005";

impl Game {
    fn acquire_oven(&mut self) {
        self.place("major_or_minor");
        self.choose_card(CLAY_OVEN);
        self.settle();
        assert!(self.owned(CLAY_OVEN));
        assert_eq!(self.observation["baking"]["player"], 0);
        assert!(self.observation["baking"]["operation"].is_null());
        assert_eq!(self.observation["baking"]["may_decline"], true);
    }

    fn begin_bake(&mut self, id: &str) {
        self.cli_apply_for(
            0,
            &[
                "begin-bake",
                "--player",
                "0",
                "--card",
                CLAY_OVEN,
                "--recipe-index",
                "0",
                "--units",
                "1",
                "--id",
                id,
            ],
        );
        self.settle();
    }

    fn finish_bake(&mut self, id: &str) {
        self.cli_apply_for(0, &["finish-bake", "--player", "0", "--id", id]);
        self.settle();
    }

    fn sow(&mut self) {
        self.apply(
            json!({"type":"choose_farm","room_costs":[],"player":0,"plan":{
                "type":"sow","plantings":[{"site":{"kind":"farm_cell","cell":2},"crop":"grain"}]
            }}),
        );
        self.settle();
    }

    fn reject_unchanged(&mut self, id: &str, command: Value) {
        let bytes = fs::read(&self.save).unwrap();
        let response = self.request(json!({"id":id,"method":"apply","command":command,"viewer":0}));
        assert_eq!(response["ok"], false, "{response}");
        assert_eq!(fs::read(&self.save).unwrap(), bytes);
    }

    fn assert_replay_position(&mut self) {
        let expected = self.observation.clone();
        let replay = self.cli(&["replay"])["observation"].clone();
        for field in ["players", "round", "phase", "spaces", "current_player"] {
            assert_eq!(replay[field], expected[field], "replay changed {field}");
        }
        assert_eq!(replay["cards"]["owned"], expected["cards"]["owned"]);
    }
}

#[test]
fn oven_immediate_bake_can_be_retried_undone_and_declined_after_repurchase() {
    let mut game = Game::new();
    game.drive_until(&PLAN, |observation| second_turn(observation, 3));
    let before = game.observation.clone();
    let record = game.cli(&["record"]);
    assert_eq!(inventory(&before, "grain"), 2);
    game.acquire_oven();
    game.restart();
    game.begin_bake("oven-immediate-bake");
    assert_eq!(inventory(&game.observation, "grain"), 1);
    assert_eq!(
        inventory(&game.observation, "food"),
        inventory(&before, "food") + 5
    );
    assert_eq!(game.observation["baking"]["baked_grain"], 1);
    game.restart();
    let resolved = game.observation.clone();
    let saved = fs::read(&game.save).unwrap();
    game.apply_id(
        "oven-immediate-bake",
        json!({"type":"begin_bake","player":0,
        "card":CLAY_OVEN,"recipe_index":0,"units":1}),
    );
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    assert_eq!(game.observation, resolved);
    game.finish_bake("finish-immediate-bake");
    game.apply(json!({"type":"undo","player":0}));
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.observation["cards"], before["cards"]);
    assert_eq!(game.cli(&["record"]), record);

    game.acquire_oven();
    game.finish_bake("decline-repurchased-oven-bake");
    assert!(game.observation["baking"].is_null());
    assert!(game.observation["pending"].is_null());
    assert_eq!(inventory(&game.observation, "grain"), 2);
    assert_eq!(
        inventory(&game.observation, "food"),
        inventory(&before, "food")
    );
    assert!(
        !game.observation["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["operation"]["target"] == "bread-bake")
    );
    game.restart();
    game.assert_replay_position();
}

fn sow_and_bake_in_order(sow_first: bool) {
    let mut game = Game::new();
    game.drive_until(&PLAN, |observation| second_turn(observation, 3));
    game.acquire_oven();
    game.finish_bake("decline-oven-offer");
    game.drive_until(&PLAN, |observation| second_turn(observation, 4));
    let before = game.observation.clone();
    assert_eq!(inventory(&before, "grain"), 3);
    game.place("sow_and_bake");
    game.reject_unchanged(
        "cannot-skip-both",
        json!({"type":"finish_action","player":0}),
    );
    if sow_first {
        game.sow();
        assert!(
            game.observation["trace"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| {
                    entry["operation"]["target"] == "crop-sow" && entry["boundary"] == "after"
                })
        );
        assert!(
            !game.observation["lifecycle_trace"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| { entry["operation"]["target"] == "bread-bake" })
        );
    }
    game.begin_bake("action-bread-bake");
    assert_eq!(game.observation["baking"]["baked_grain"], 1);
    assert!(
        inventory(&game.observation, "grain") >= 1,
        "quota rejection must have enough grain for another conversion"
    );
    game.restart();
    game.reject_unchanged(
        "same-period-oven-quota",
        json!({"type":"convert_card",
        "player":0,"card":CLAY_OVEN,"recipe_index":0,"units":1}),
    );
    game.finish_bake("finish-action-baking");
    if !sow_first {
        assert!(
            game.observation["lifecycle_trace"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| {
                    entry["operation"]["target"] == "bread-bake" && entry["boundary"] == "after"
                })
        );
        assert!(
            !game.observation["trace"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| { entry["operation"]["target"] == "crop-sow" })
        );
        game.sow();
    }
    assert!(!game.observation["pending"].is_null());
    game.cli_apply_for(
        0,
        &[
            "finish-action",
            "--player",
            "0",
            "--id",
            "finish-sowing-and-baking",
        ],
    );
    game.settle();
    assert!(game.observation["pending"].is_null());
    assert!(game.observation["baking"].is_null());
    assert_eq!(inventory(&game.observation, "grain"), 1);
    assert_eq!(
        inventory(&game.observation, "food"),
        inventory(&before, "food") + 5
    );
    assert_eq!(
        game.observation["players"][0]["farm"]["cells"][2]["stacks"][0]["count"],
        3
    );
    for (field, target) in [("trace", "crop-sow"), ("lifecycle_trace", "bread-bake")] {
        assert_eq!(
            game.observation[field]
                .as_array()
                .unwrap()
                .iter()
                .filter(|entry| {
                    entry["operation"]["target"] == target && entry["boundary"] == "after"
                })
                .count(),
            1,
            "each branch must complete exactly once"
        );
    }
    game.restart();
    game.assert_replay_position();
}

#[test]
fn sow_then_bake_preserves_the_one_grain_oven_quota() {
    sow_and_bake_in_order(true);
}

#[test]
fn bake_then_sow_preserves_the_one_grain_oven_quota() {
    sow_and_bake_in_order(false);
}
