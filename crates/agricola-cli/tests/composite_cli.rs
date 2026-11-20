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
    "p5_wood_4",
    "p5_clay_3",
];

impl Game {
    fn drive_until(&mut self, plan: &[[&str; 2]], stop: impl Fn(&Value) -> bool) {
        for _ in 0..6000 {
            self.observe_decision();
            if stop(&self.observation) {
                return;
            }
            let actions = self.observation["legal_actions"].as_array().unwrap();
            let command =
                if let Some(advance) = actions.iter().find(|action| action["type"] == "advance") {
                    advance.clone()
                } else if let Some(feed) = actions
                    .iter()
                    .filter(|action| action["type"] == "feed")
                    .max_by_key(|action| action["food"].as_u64().unwrap())
                {
                    feed.clone()
                } else if let Some(plow) = actions.iter().find(|action| {
                    action["type"] == "choose_farm" && action["plan"]["type"] == "plow"
                }) {
                    plow.clone()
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
                                    && (RESOURCE_SPACES
                                        .contains(&action["space"].as_str().unwrap())
                                        || action["space"] == "plow_field")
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

fn first_turn(observation: &Value, round: u8) -> bool {
    observation["round"] == round
        && observation["phase"] == "work"
        && observation["current_player"] == 0
        && observation["pending"].is_null()
        && observation["lifecycle"].is_null()
        && observation["players"][0]["workers"][0].is_null()
}

fn inventory(observation: &Value, good: &str) -> u64 {
    observation["players"][0]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

const P5_SPACE: &str = "p5_build_room_or_traveling_players";

impl Game {
    fn choose_farm(&mut self, plan: Value) {
        self.apply(json!({"type":"choose_farm","room_costs":vec![json!({"kind":"ordinary"}); plan["rooms"].as_array().map_or(0, Vec::len)],"player":0,"plan":plan}));
        self.settle();
    }

    fn finish_action(&mut self, id: &str) {
        self.cli_apply_for(0, &["finish-action", "--player", "0", "--id", id]);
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

fn accumulated_food(observation: &Value) -> u64 {
    observation["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == P5_SPACE)
        .unwrap()["accumulation"]["food"]
        .as_u64()
        .unwrap_or(0)
}

#[test]
fn five_player_room_branch_preserves_food_and_undo_can_select_traveling_players() {
    let plan = [
        ["p5_wood_4", "reed_bank"],
        ["forest", "p5_reed_stone_wood"],
        [P5_SPACE, "grain_seeds"],
    ];
    let mut game = Game::new();
    game.drive_until(&plan, |observation| first_turn(observation, 3));
    let before = game.observation.clone();
    let record = game.cli(&["record"]);
    let food = accumulated_food(&before);
    assert_eq!(food, 3);
    let trace_start = before["trace"].as_array().unwrap().len();
    game.place(P5_SPACE);
    game.reject_unchanged(
        "room-branch-no-stable",
        json!({"type":"choose_farm","room_costs":[{"kind":"ordinary"}],"player":0,
        "plan":{"type":"build","rooms":[2],"stables":[3]}}),
    );
    game.choose_farm(json!({"type":"build","rooms":[2],"stables":[]}));
    assert!(game.observation["pending"].is_null());
    assert_eq!(
        game.observation["players"][0]["farm"]["cells"][2]["kind"],
        "room"
    );
    assert_eq!(accumulated_food(&game.observation), food);
    assert_eq!(
        inventory(&game.observation, "food"),
        inventory(&before, "food")
    );
    assert!(
        !game.observation["trace"].as_array().unwrap()[trace_start..]
            .iter()
            .any(|event| event["operation"]["target"] == "goods-take")
    );
    let room_after = game.observation["trace"].as_array().unwrap()[trace_start..]
        .iter()
        .find(|event| event["operation"]["target"] == "action-use" && event["boundary"] == "after")
        .unwrap();
    assert_eq!(
        room_after["action_use"]["completed_branches"],
        json!(["build_room"])
    );
    game.restart();
    game.apply(json!({"type":"undo","player":0}));
    assert_eq!(game.observation["players"], before["players"]);
    assert_eq!(game.cli(&["record"]), record);

    game.place(P5_SPACE);
    game.cli_apply_for(
        0,
        &[
            "choose-traveling-players",
            "--player",
            "0",
            "--id",
            "take-traveling-food",
        ],
    );
    game.restart();
    let saved = fs::read(&game.save).unwrap();
    game.apply_id(
        "take-traveling-food",
        json!({"type":"choose_traveling_players","player":0}),
    );
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    game.settle();
    assert_eq!(accumulated_food(&game.observation), 0);
    assert_eq!(
        inventory(&game.observation, "food"),
        inventory(&before, "food") + food
    );
    assert_eq!(
        game.observation["players"][0]["farm"],
        before["players"][0]["farm"]
    );
    assert!(
        game.observation["trace"].as_array().unwrap()[trace_start..]
            .iter()
            .any(|event| event["operation"]["target"] == "goods-take"
                && event["boundary"] == "after")
    );
    let traveling_after = game.observation["trace"].as_array().unwrap()[trace_start..]
        .iter()
        .find(|event| event["operation"]["target"] == "action-use" && event["boundary"] == "after")
        .unwrap();
    assert_eq!(
        traveling_after["action_use"]["completed_branches"],
        json!(["traveling_players"])
    );
    game.restart();
    game.assert_replay_position();
}

#[test]
fn renovation_followups_and_plow_then_sow_survive_a_legal_fourteen_round_route() {
    let mut plan = [["day_laborer", "fishing"]; 14];
    plan[0] = ["p5_clay_3", "p5_reed_stone_wood"];
    plan[1] = ["p5_clay_3", "p5_reed_stone_wood"];
    plan[2] = ["p5_wood_4", "grain_seeds"];
    plan[6] = ["renovate_then_improvement", "day_laborer"];
    plan[12] = ["plow_and_sow", "day_laborer"];
    plan[13] = ["renovate_then_fences", "day_laborer"];
    let mut game = Game::new();
    game.drive_until(&plan, |observation| first_turn(observation, 7));
    game.place("renovate_then_improvement");
    game.reject_unchanged(
        "cannot-skip-renovation",
        json!({"type":"finish_action","player":0}),
    );
    game.reject_unchanged(
        "cannot-buy-before-renovation",
        json!({"type":"choose_card","player":0,
        "card":"101001","cost":{"kind":"resources"}}),
    );
    game.choose_farm(json!({"type":"renovate", "route":"next_material"}));
    assert_eq!(game.observation["players"][0]["farm"]["material"], "clay");
    assert!(!game.observation["pending"].is_null());
    assert!(!game.owned("101001"));
    game.restart();
    game.choose_card("101001");
    game.settle();
    assert!(game.owned("101001"));
    assert!(game.observation["pending"].is_null());

    game.drive_until(&plan, |observation| first_turn(observation, 13));
    game.place("plow_and_sow");
    game.reject_unchanged(
        "cannot-skip-cultivation",
        json!({"type":"finish_action","player":0}),
    );
    game.choose_farm(json!({"type":"plow","source":{"kind":"ordinary"},"cells":[2]}));
    assert_eq!(
        game.observation["players"][0]["farm"]["cells"][2]["kind"],
        "field"
    );
    assert_eq!(
        game.observation["players"][0]["farm"]["cells"][2]["stacks"],
        serde_json::json!([])
    );
    assert!(!game.observation["pending"].is_null());
    game.restart();
    game.choose_farm(
        json!({"type":"sow","plantings":[{"site":{"kind":"farm_cell","cell":2},"crop":"grain"}]}),
    );
    game.finish_action("finish-cultivation");
    assert_eq!(
        game.observation["players"][0]["farm"]["cells"][2]["stacks"][0]["count"],
        3
    );
    assert!(game.observation["pending"].is_null());

    game.drive_until(&plan, |observation| first_turn(observation, 14));
    game.place("renovate_then_fences");
    game.choose_farm(json!({"type":"renovate", "route":"next_material"}));
    assert_eq!(game.observation["players"][0]["farm"]["material"], "stone");
    assert!(
        game.observation["players"][0]["farm"]["fences"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(!game.observation["pending"].is_null());
    game.restart();
    let fence = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "choose_farm" && action["plan"]["type"] == "fence")
        .expect("the renovated house must offer affordable fencing")
        .clone();
    game.apply(fence);
    game.settle();
    assert!(
        !game.observation["players"][0]["farm"]["fences"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(game.observation["pending"].is_null());
    game.restart();
    game.assert_replay_position();
}
