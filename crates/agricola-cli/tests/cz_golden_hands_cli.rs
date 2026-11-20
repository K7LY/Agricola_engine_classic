#[allow(dead_code)]
mod support;

use agricola_core::Game as CoreGame;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const GOLDEN_HANDS: &str = "107013";
const FIREPLACE: &str = "101001";
const FILLER_SPACES: &[&str] = &[
    "day_laborer",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
    "p5_wood_4",
    "p5_clay_3",
    "grain_seeds",
    "forest",
];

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
        let command = [
            "advance",
            "finish_timing",
            "finish_action",
            "choose_traveling_players",
        ]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .or_else(|| {
            actions.iter().find(|action| {
                action["type"] == "place"
                    && action["player"] != 0
                    && FILLER_SPACES.contains(&action["space"].as_str().unwrap())
                    && !reserved.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Golden Hands route stopped: round={}, player={}, pending={}, lifecycle={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["lifecycle"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Golden Hands route exceeded its two-round continuation bound");
}

fn turn(game: &mut Game, round: u8, used: usize, reserved: &[&str]) {
    drive_until(game, reserved, |view| {
        view["round"] == round
            && view["current_player"] == 0
            && settled(view)
            && view["players"][0]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|space| !space.is_null())
                .count()
                == used
            && view["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["type"] == "place" && action["player"] == 0)
    });
}

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][0]["inventory"][good].as_u64().unwrap_or(0)
}

fn normal_deal() -> Game {
    let golden = CardId::try_from(107013).unwrap();
    let seed = (0..1000)
        .find(|&seed| {
            let view = CoreGame::with_decks(seed, 0, vec![Deck::E, Deck::Cz])
                .unwrap()
                .observe(0)
                .unwrap();
            view.cards.hand.contains(&golden)
                && view.spaces.iter().any(|space| space.id == "major_or_minor")
        })
        .expect("a normal E/Cz deal contains Golden Hands and the first-round improvement space");
    let game = Game::new_with_decks(seed, "e,cz");
    assert_eq!(game.observation["decks"], json!(["cz", "e"]));
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(GOLDEN_HANDS)),
        "seed {seed} did not normally deal Golden Hands"
    );
    game
}

fn retry_cli(game: &mut Game, args: &[&str]) {
    game.cli_apply_for(0, args);
    let accepted = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(0, args);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "retry changed the private save"
    );
    game.restart();
}

fn assert_replay(game: &mut Game) {
    assert!(settled(&game.observation));
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Golden Hands public replay changed the observation"
    );
}

fn purchase(game: &mut Game, cost: &Value) {
    let before = game.observation.clone();
    let action_event_id = before["pending"]["action_event_id"].clone();
    retry_cli(
        game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            FIREPLACE,
            "--cost",
            &cost.to_string(),
            "--id",
            "golden-fireplace-choice",
        ],
    );
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let choice = save["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "golden-fireplace-choice")
        .unwrap();
    assert_eq!(choice["command"]["cost"], *cost);

    drive_until(game, &[], |view| {
        view["pending"]["next_stage"] == "card_payment_body" && view["lifecycle"].is_null()
    });
    let payment = json!({"clay":1,"wood":1});
    assert_eq!(game.observation["pending"]["card"]["payment"], payment);
    for good in ["wood", "clay", "food"] {
        assert_eq!(stock(&game.observation, good), stock(&before, good));
    }
    assert!(!game.owned(FIREPLACE));
    retry_cli(game, &["advance", "--id", "golden-fireplace-payment"]);
    for good in ["wood", "clay"] {
        assert_eq!(stock(&game.observation, good), stock(&before, good) - 1);
    }
    assert_eq!(stock(&game.observation, "food"), stock(&before, "food"));
    assert!(!game.owned(FIREPLACE));

    drive_until(game, &[], |view| {
        view["pending"]["next_stage"] == "card_body" && view["lifecycle"].is_null()
    });
    assert!(!game.owned(FIREPLACE));
    retry_cli(game, &["advance", "--id", "golden-fireplace-body"]);
    assert!(game.owned(FIREPLACE));
    drive_until(game, &[], settled);
    for (stage, target) in [
        ("card_payment_body", "goods-pay"),
        ("card_body", "card-play"),
    ] {
        let events: Vec<_> = game.observation["trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["stage"] == stage && event["card"]["card"] == FIREPLACE)
            .collect();
        assert_eq!(events.len(), 1, "{stage} was not applied exactly once");
        assert_eq!(events[0]["operation"]["target"], target);
        assert_eq!(events[0]["card"]["payment"], payment);
        if stage == "card_body" {
            assert_eq!(events[0]["operation"]["parent_event_id"], action_event_id);
        }
    }
    let record = game.cli(&["record"]);
    let decisions: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_card" && entry["command"]["card"] == FIREPLACE
        })
        .collect();
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0]["command"]["cost"], *cost);
    assert_replay(game);
}

#[test]
fn golden_hands_normal_e_cz_deal_substitutes_actual_payment_with_retry_undo_and_public_replay() {
    let mut game = normal_deal();
    let reserved = ["p5_wood_4", "starting_player"];
    turn(&mut game, 1, 0, &reserved);
    game.place("p5_wood_4");
    turn(&mut game, 1, 1, &reserved);
    assert_eq!(stock(&game.observation, "wood"), 4);
    let food = stock(&game.observation, "food");
    game.place("starting_player");
    retry_cli(
        &mut game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            GOLDEN_HANDS,
            "--id",
            "golden-play",
        ],
    );
    let reserved = ["p5_clay_3", "major_or_minor"];
    turn(&mut game, 2, 0, &reserved);
    assert!(game.owned(GOLDEN_HANDS));
    assert_eq!(stock(&game.observation, "food"), food - 1);
    let plays: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == GOLDEN_HANDS)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({"food":1}));

    game.place("p5_clay_3");
    turn(&mut game, 2, 1, &reserved);
    assert_eq!(stock(&game.observation, "wood"), 4);
    assert!(stock(&game.observation, "clay") >= 1);
    let checkpoint = game.observation.clone();
    let checkpoint_record = game.cli(&["record"]);
    game.place("major_or_minor");
    let cost = json!({
        "kind":"resource_substitution", "source":GOLDEN_HANDS,
        "from":"clay", "to":"wood", "base":{"kind":"resources"}
    });
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| {
                action["type"] == "choose_card"
                    && action["player"] == 0
                    && action["card"] == FIREPLACE
                    && action["cost"] == cost
            }),
        "Fireplace did not offer the explicit clay-to-wood substitution"
    );
    let saved = fs::read(&game.save).unwrap();
    let rejected = game.request(json!({
        "id":"golden-missing-destination", "method":"apply", "viewer":0,
        "command":{"type":"choose_card", "player":0, "card":FIREPLACE,
            "cost":{"kind":"resource_substitution", "source":GOLDEN_HANDS,
                "from":"clay", "base":{"kind":"resources"}}}
    }));
    assert_eq!(rejected["ok"], false);
    assert!(rejected["error"].as_str().unwrap().contains("to"));
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "a cost without its destination changed the save"
    );
    game.restart();
    purchase(&mut game, &cost);

    retry_cli(
        &mut game,
        &["undo", "--player", "0", "--id", "golden-undo-purchase"],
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
        "current_player",
    ] {
        assert!(
            game.observation[field] == checkpoint[field],
            "Undo changed {field}"
        );
    }
    assert!(game.owned(GOLDEN_HANDS));
    assert!(!game.owned(FIREPLACE));
    assert!(
        game.cli(&["record"]) == checkpoint_record,
        "Undo changed the public record"
    );
    assert_replay(&mut game);
}
