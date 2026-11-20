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
            let command =
                if let Some(advance) = actions.iter().find(|action| action["type"] == "advance") {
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

fn inventory(observation: &Value, good: &str) -> u64 {
    observation["players"][0]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn ready_for_round(observation: &Value, round: u8) -> bool {
    observation["round"] == round
        && observation["phase"] == "work"
        && observation["current_player"] == 0
        && observation["pending"].is_null()
        && observation["lifecycle"].is_null()
}

fn house(animal: &str) -> Value {
    json!({"pen":{"type":"house"},"animal":animal,"count":1})
}

fn stable(animal: &str, cell: u8) -> Value {
    json!({"pen":{"type":"unfenced_stable","cell":cell},"animal":animal,"count":1})
}

#[test]
fn cattle_market_payment_receipt_and_housing_resume_and_undo_as_one_attempt() {
    let mut game = Game::new();
    let initial = game.observation.clone();
    game.place("p5_take_animals");
    game.cli_apply_for(
        0,
        &[
            "choose-animal",
            "--player",
            "0",
            "--choice",
            "cattle",
            "--id",
            "choose-cattle",
        ],
    );
    for _ in 0..24 {
        if inventory(&game.observation, "food") == inventory(&initial, "food") - 1 {
            break;
        }
        game.advance();
    }
    assert_eq!(
        inventory(&game.observation, "food"),
        inventory(&initial, "food") - 1
    );
    assert_eq!(
        inventory(&game.observation, "cattle"),
        0,
        "payment precedes receipt"
    );
    game.restart();
    game.settle();
    assert_eq!(game.observation["housing"]["player"], 0);
    assert_eq!(inventory(&game.observation, "cattle"), 1);
    assert_eq!(game.observation["players"][0]["housing_pending"], true);
    let plan = json!({"placements":[house("cattle")],"released":{}});
    game.cli_apply_for(
        0,
        &[
            "housing",
            "--player",
            "0",
            "--plan",
            &plan.to_string(),
            "--id",
            "house-cattle",
        ],
    );
    game.settle();
    assert_eq!(
        game.observation["players"][0]["housing"],
        json!([house("cattle")])
    );
    assert_eq!(game.observation["players"][0]["housing_pending"], false);
    assert!(game.observation["pending"].is_null());
    assert_eq!(game.observation["current_player"], 1);
    game.restart();
    game.apply(json!({"type":"undo","player":0}));
    assert_eq!(game.observation["players"], initial["players"]);
    assert_eq!(game.observation["spaces"], initial["spaces"]);
    assert!(game.observation["housing"].is_null());
    assert_eq!(game.cli(&["record"])["commands"], json!([]));
    assert_eq!(
        game.cli(&["replay"])["observation"]["players"],
        initial["players"]
    );
}

#[test]
fn accumulated_sheep_are_received_together_and_can_be_cooked_before_housing() {
    let plan = [
        ["p5_clay_3", "day_laborer"],
        ["major_or_minor", "day_laborer"],
        ["grain_seeds", "day_laborer"],
        ["sheep", "day_laborer"],
    ];
    let mut game = Game::new();
    game.drive_until(&plan, |observation| ready_for_round(observation, 2));
    game.place("major_or_minor");
    game.choose_card("101001");
    game.settle();
    assert!(game.owned("101001"));
    game.drive_until(&plan, |observation| ready_for_round(observation, 4));
    let food_before = inventory(&game.observation, "food");
    let before_take = game.observation.clone();
    let record_before_take = game.cli(&["record"]);
    game.place("sheep");
    assert_eq!(inventory(&game.observation, "sheep"), 2);
    assert_eq!(game.observation["housing"]["player"], 0);
    let receipts: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == 0
                && event["space"] == "sheep"
                && event["stage"] == "goods_receive_body"
        })
        .collect();
    assert_eq!(
        receipts.len(),
        1,
        "same-species accumulation is one receipt"
    );
    assert_eq!(receipts[0]["goods"].as_array().unwrap().len(), 1);
    assert_eq!(receipts[0]["goods"][0]["goods"]["sheep"], 2);
    let receipt_count = receipts.len();
    game.restart();
    game.cli_apply_for(
        0,
        &[
            "convert-card",
            "--player",
            "0",
            "--card",
            "101001",
            "--recipe-index",
            "1",
            "--units",
            "2",
            "--id",
            "cook-sheep",
        ],
    );
    game.settle();
    assert_eq!(inventory(&game.observation, "sheep"), 0);
    assert_eq!(inventory(&game.observation, "food"), food_before + 4);
    assert_eq!(
        game.observation["housing"]["player"], 0,
        "conversion resumes the pending housing decision"
    );
    game.apply(json!({"type":"choose_housing","player":0,"plan":{"placements":[],"released":{}}}));
    game.settle();
    assert_eq!(game.observation["current_player"], 1);
    assert!(game.observation["pending"].is_null());
    assert_eq!(game.observation["players"][0]["housing"], json!([]));
    assert_eq!(
        game.observation["trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| {
                event["actor"] == 0
                    && event["space"] == "sheep"
                    && event["stage"] == "goods_receive_body"
            })
            .count(),
        receipt_count,
        "resuming must not receive the sheep twice"
    );
    let replay = game.cli(&["replay"]);
    assert_eq!(
        replay["observation"]["players"],
        game.observation["players"]
    );
    let record = game.cli(&["record"]);
    assert!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["command"]["type"] != "undo")
    );
    game.apply(json!({"type":"undo","player":0}));
    assert_eq!(game.observation["players"], before_take["players"]);
    assert_eq!(game.observation["spaces"], before_take["spaces"]);
    assert_eq!(
        game.cli(&["record"]),
        record_before_take,
        "cooking inside housing must retain the parent placement undo checkpoint"
    );
}

#[test]
fn a_pair_in_separate_pens_breeds_once_into_the_remaining_stable() {
    let plan = [
        ["p5_wood_4", "build_rooms_or_stables"],
        ["day_laborer", "fishing"],
        ["day_laborer", "p5_build_room_or_traveling_players"],
        ["sheep", "day_laborer"],
    ];
    let mut game = Game::new();
    game.place("p5_wood_4");
    game.drive_until(&plan, |observation| {
        observation["round"] == 1
            && observation["current_player"] == 0
            && observation["pending"].is_null()
            && !observation["players"][0]["workers"][0].is_null()
    });
    game.place("build_rooms_or_stables");
    game.apply(
        json!({"type":"choose_farm","room_costs":[],"player":0,"plan":{"type":"build","rooms":[],"stables":[2,3]}}),
    );
    game.settle();
    game.drive_until(&plan, |observation| ready_for_round(observation, 4));
    game.place("sheep");
    assert_eq!(inventory(&game.observation, "sheep"), 2);
    game.apply(json!({"type":"choose_housing","player":0,"plan":{"placements":[house("sheep"),stable("sheep",2)],"released":{}}}));
    game.settle();
    game.drive_until(&plan, |observation| observation["breeding"]["player"] == 0);
    assert_eq!(inventory(&game.observation, "sheep"), 2);
    let placements = json!([house("sheep"), stable("sheep", 2), stable("sheep", 3)]);
    let command = json!({"type":"choose_breeding","player":0,"offspring":{"sheep":1},"placements":placements});
    game.cli_apply_for(
        0,
        &[
            "breed",
            "--player",
            "0",
            "--offspring",
            "{\"sheep\":1}",
            "--placements",
            &placements.to_string(),
            "--id",
            "breed-one-sheep",
        ],
    );
    game.settle();
    assert_eq!(inventory(&game.observation, "sheep"), 3);
    assert_eq!(game.observation["players"][0]["housing"], placements);
    game.restart();
    let before_retry = fs::read(&game.save).unwrap();
    game.apply_id("breed-one-sheep", command);
    assert_eq!(fs::read(&game.save).unwrap(), before_retry);
    assert_eq!(inventory(&game.observation, "sheep"), 3);
    let replay = game.cli(&["replay"]);
    assert_eq!(
        replay["observation"]["players"],
        game.observation["players"]
    );
}
