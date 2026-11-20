#[allow(dead_code)]
mod support;

use agricola_core::cards::{CardId, Deck};
use agricola_core::farm::Farm;
use agricola_core::{Game as CoreGame, Inventory};
use serde_json::{Value, json};
use std::fs;
use support::{Game, canonical_replay_observation};

const WAGON: &str = "107016";
const HOPS: &str = "107018";
const FILLER: &[&str] = &[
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
    for _ in 0..1800 {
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
            actions
                .iter()
                .filter(|action| action["type"] == "feed")
                .max_by_key(|action| action["food"].as_u64().unwrap())
        })
        .or_else(|| {
            actions.iter().find(|action| {
                action["type"] == "place"
                    && action["player"] != 0
                    && FILLER.contains(&action["space"].as_str().unwrap())
                    && !reserved.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "Cz marker route stopped: round={}, player={}, pending={}, lifecycle={}",
                game.observation["round"],
                game.observation["decision_player"],
                game.observation["pending"],
                game.observation["lifecycle"]
            )
        })
        .clone();
        game.apply(command);
    }
    panic!("Cz marker route exceeded its continuation bound");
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

fn farm(view: &Value) -> Farm {
    serde_json::from_value(view["players"][0]["farm"].clone()).unwrap()
}

fn normal_deal(card: CardId) -> Game {
    let seed = (0..1000)
        .find(|&seed| {
            let view = CoreGame::with_decks(seed, 0, vec![Deck::E, Deck::Cz])
                .unwrap()
                .observe(0)
                .unwrap();
            view.cards.hand.contains(&card)
                && (card != CardId::HopsField
                    || view.spaces.iter().any(|space| space.id == "sow_and_bake"))
        })
        .expect("a normal E/Cz deal contains the target card and action space");
    let mut game = Game::new_with_decks(seed, "e,cz");
    let owner = game.request(json!({"id":"cz-marker-hand","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    assert_eq!(owner["result"]["decks"], json!(["cz", "e"]));
    assert!(
        owner["result"]["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(card)),
        "seed {seed} did not normally deal the target card"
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

fn option(view: &Value, movement: &Value) -> Option<Value> {
    view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| {
            action["type"] == "choose_effect_option"
                && action["player"] == 0
                && action["option"]["kind"] == "farm_card_movement"
                && action["option"]["movement"] == *movement
        })
        .cloned()
}

fn play(game: &mut Game, card: &str, movement: &Value, id: &str) -> Value {
    game.place("starting_player");
    retry_cli(
        game,
        &["choose-card", "--player", "0", "--card", card, "--id", id],
    );
    drive_until(game, &[], |view| option(view, movement).is_some());
    assert!(game.owned(card));
    let plays: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == card)
        .collect();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["card"]["payment"], json!({}));
    let choice = option(&game.observation, movement).unwrap();
    assert_eq!(
        choice["key"]["instance_id"],
        plays[0]["operation"]["event_id"]
    );
    assert_eq!(choice["key"]["ability_index"], 0);
    choice
}

fn choose(game: &mut Game, choice: &Value, id: &str) {
    retry_cli(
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
            id,
        ],
    );
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert!(
        saved["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["id"] == id && entry["command"] == *choice),
        "the save lost the exact runtime marker choice"
    );
}

fn body(view: &Value, card: &str, subject: &str) -> bool {
    view["lifecycle"]["subject"]["type"] == subject
        && view["lifecycle"]["subject"]["source"]["source"]["source"]["card"] == card
        && view["lifecycle"]["boundary"].is_null()
        && view["lifecycle"]["requires_choice"] == false
}

fn pay_and_place(game: &mut Game, card: &str, choice: &Value, amount: u64, id: &str) -> Value {
    let wood = stock(&game.observation, "wood");
    let before_farm = game.observation["players"][0]["farm"].clone();
    choose(game, choice, &format!("{id}-choice"));
    drive_until(game, &[], |view| body(view, card, "ability_payment"));
    let payment = game.observation["lifecycle"].clone();
    assert_eq!(payment["operation"]["target"], "goods-pay");
    assert_eq!(payment["subject"]["goods"], json!({"wood":amount}));
    assert_eq!(payment["subject"]["source"]["key"], choice["key"]);
    assert_eq!(
        payment["subject"]["source"]["source"]["source"]["activation_event_id"],
        choice["key"]["instance_id"]
    );
    assert_eq!(stock(&game.observation, "wood"), wood);
    game.restart();
    retry_cli(game, &["advance", "--id", &format!("{id}-payment")]);
    assert_eq!(stock(&game.observation, "wood"), wood - amount);
    assert!(
        game.observation["players"][0]["farm"] == before_farm,
        "payment moved a marker early"
    );
    drive_until(game, &[], |view| body(view, card, "card_farm_movement"));
    let placing = game.observation["lifecycle"].clone();
    assert_eq!(placing["subject"]["source"], payment["subject"]["source"]);
    assert_eq!(placing["subject"]["movement"], choice["option"]["movement"]);
    assert_eq!(
        placing["operation"]["parent_event_id"],
        placing["subject"]["source"]["trigger_event_id"]
    );
    assert!(
        game.observation["players"][0]["farm"] == before_farm,
        "marker moved before its body"
    );
    game.restart();
    retry_cli(game, &["advance", "--id", &format!("{id}-body")]);
    assert_eq!(stock(&game.observation, "wood"), wood - amount);
    placing
}

fn assert_record_option(game: &mut Game, card: &str, ability: u8, movement: &Value) {
    let record = game.cli(&["record"]);
    let choices: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["command"]["type"] == "choose_effect_option"
                && entry["command"]["effect"]["source_card"] == card
                && entry["command"]["effect"]["ability_index"] == ability
        })
        .collect();
    assert_eq!(choices.len(), 1);
    assert_eq!(
        choices[0]["command"]["effect"],
        json!({"kind":"ability","source_card":card,"ability_index":ability})
    );
    assert_eq!(choices[0]["command"]["option"]["movement"], *movement);
    assert!(choices[0]["command"].get("key").is_none());
}

fn assert_replay(game: &mut Game) {
    assert!(settled(&game.observation));
    let replay = canonical_replay_observation(game.cli(&["replay"])["observation"].clone());
    let live = canonical_replay_observation(game.observation.clone());
    assert!(
        replay == live,
        "Cz marker public replay changed the observation"
    );
}

fn undo_to(game: &mut Game, before: &Value, record: &Value, id: &str) {
    retry_cli(game, &["undo", "--player", "0", "--id", id]);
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
            game.observation[field] == before[field],
            "Undo changed {field}"
        );
    }
    assert!(
        game.cli(&["record"]) == *record,
        "Undo changed the public record"
    );
    assert_replay(game);
}

#[test]
fn wagon_fort_normal_e_cz_deal_spends_and_returns_real_fences_with_retry_undo_and_replay() {
    let mut game = normal_deal(CardId::WagonFort);
    turn(&mut game, 1, 0, &["forest", "starting_player"]);
    game.place("forest");
    turn(&mut game, 1, 1, &["starting_player"]);
    assert_eq!(stock(&game.observation, "wood"), 3);
    let checkpoint = game.observation.clone();
    let record = game.cli(&["record"]);
    let movement = json!({"kind":"place_wagon_fort","cells":[2,3,4]});
    let choice = play(&mut game, WAGON, &movement, "wagon-play-first");
    let placing = pay_and_place(&mut game, WAGON, &choice, 3, "wagon-first");
    drive_until(&mut game, &[], settled);
    assert_eq!(farm(&game.observation).used_fence_pieces(), 3);
    assert_eq!(farm(&game.observation).unused_cells().len(), 10);
    assert_eq!(
        game.observation["players"][0]["farm"]["purpose_markers"],
        json!({"2":{"kind":"wagon_fort"},"3":{"kind":"wagon_fort"},"4":{"kind":"wagon_fort"}})
    );
    assert_eq!(stock(&game.observation, "wood"), 0);
    let movements: Vec<_> = game.observation["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["boundary"].is_null()
                && event["result"]["source"]["source"]["source"]["card"] == WAGON
                && event["result"]["type"] == "card_farm_movement"
        })
        .collect();
    assert_eq!(movements.len(), 1);
    assert_eq!(movements[0]["operation"], placing["operation"]);
    assert!(
        game.observation["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| event["operation"]["target"] != "fence-build")
    );
    assert_record_option(&mut game, WAGON, 0, &movement);
    game.restart();
    assert_replay(&mut game);
    undo_to(&mut game, &checkpoint, &record, "wagon-undo-play");
    assert!(!game.owned(WAGON));
    assert_eq!(farm(&game.observation).used_fence_pieces(), 0);
    assert_eq!(stock(&game.observation, "wood"), 3);

    let choice = play(&mut game, WAGON, &movement, "wagon-play-final");
    pay_and_place(&mut game, WAGON, &choice, 3, "wagon-final");
    drive_until(&mut game, &[], settled);
    let before_return = game.observation.clone();
    let before_return_record = game.cli(&["record"]);
    let owner = game.request(json!({"id":"wagon-owner-return","method":"observe","player":0}));
    assert_eq!(owner["ok"], true);
    let returning = json!({"kind":"return_wagon_fort","cells":[2]});
    let choice = option(&owner["result"], &returning).expect("the actual Wagon piece may return");
    assert_eq!(choice["key"]["ability_index"], 1);
    choose(&mut game, &choice, "wagon-return-choice");
    drive_until(&mut game, &[], |view| {
        body(view, WAGON, "card_farm_movement")
    });
    assert_eq!(
        game.observation["lifecycle"]["operation"]["target"],
        "wagon-fort-return"
    );
    assert_eq!(farm(&game.observation).used_fence_pieces(), 3);
    retry_cli(&mut game, &["advance", "--id", "wagon-return-body"]);
    drive_until(&mut game, &[], settled);
    assert_eq!(farm(&game.observation).used_fence_pieces(), 2);
    assert_eq!(farm(&game.observation).unused_cells().len(), 11);
    assert_eq!(stock(&game.observation, "wood"), 0);
    assert_eq!(
        game.observation["players"][0]["farm"]["purpose_markers"],
        json!({"3":{"kind":"wagon_fort"},"4":{"kind":"wagon_fort"}})
    );
    assert!(farm(&game.observation).fences().is_empty());
    assert_record_option(&mut game, WAGON, 1, &returning);
    game.restart();
    assert_replay(&mut game);
    undo_to(
        &mut game,
        &before_return,
        &before_return_record,
        "wagon-undo-return",
    );
    assert_eq!(farm(&game.observation).used_fence_pieces(), 3);
    assert_eq!(stock(&game.observation, "wood"), 0);
}

#[test]
fn hops_field_normal_e_cz_deal_uses_a_plowed_field_and_receives_food_after_payment_and_placement() {
    let mut game = normal_deal(CardId::HopsField);
    let reserved = ["forest", "grain_seeds", "sow_and_bake"];
    turn(&mut game, 1, 0, &reserved);
    game.place("forest");
    turn(&mut game, 1, 1, &reserved);
    game.place("grain_seeds");
    let reserved = ["starting_player", "plow_field", "sow_and_bake"];
    turn(&mut game, 2, 0, &reserved);
    game.place("plow_field");
    let plow = json!({"type":"plow","source":{"kind":"ordinary"},"cells":[2]});
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "choose_farm" && action["plan"] == plow)
    );
    retry_cli(
        &mut game,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &plow.to_string(),
            "--id",
            "hops-plow",
        ],
    );
    turn(&mut game, 2, 1, &reserved);
    assert_eq!(stock(&game.observation, "wood"), 3);
    assert_eq!(stock(&game.observation, "grain"), 1);
    assert_eq!(farm(&game.observation).empty_fields().len(), 1);
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "place" && action["space"] == "sow_and_bake")
    );
    let checkpoint = game.observation.clone();
    let record = game.cli(&["record"]);
    let food = stock(&checkpoint, "food");
    let fields_score = farm(&checkpoint).score(&Inventory::new()).fields;
    let movement = json!({"kind":"place_hops_field","cell":2,"fences":3});
    let choice = play(&mut game, HOPS, &movement, "hops-play-first");
    let placing = pay_and_place(&mut game, HOPS, &choice, 3, "hops-first");
    assert_eq!(farm(&game.observation).used_fence_pieces(), 3);
    assert_eq!(stock(&game.observation, "food"), food);
    drive_until(&mut game, &[], |view| body(view, HOPS, "ability_receipt"));
    let receipt = game.observation["lifecycle"].clone();
    assert_eq!(receipt["subject"]["source"], placing["subject"]["source"]);
    assert_eq!(
        receipt["operation"]["parent_event_id"],
        placing["operation"]["event_id"]
    );
    assert_eq!(receipt["subject"]["from"], json!({"kind":"general_stock"}));
    assert_eq!(receipt["subject"]["goods"], json!({"food":3}));
    game.restart();
    retry_cli(&mut game, &["advance", "--id", "hops-food-body"]);
    assert_eq!(stock(&game.observation, "food"), food + 3);
    drive_until(&mut game, &[], settled);
    assert_eq!(stock(&game.observation, "wood"), 0);
    assert_eq!(stock(&game.observation, "grain"), 1);
    assert_eq!(farm(&game.observation).hops_fence_count(), 3);
    assert!(
        farm(&game.observation).fields() == farm(&checkpoint).fields(),
        "Hops changed the physical field identity"
    );
    assert_eq!(
        farm(&game.observation).score(&Inventory::new()).fields,
        fields_score
    );
    assert!(farm(&game.observation).empty_fields().is_empty());
    assert!(farm(&game.observation).fences().is_empty());
    assert_eq!(
        game.observation["players"][0]["farm"]["purpose_markers"],
        json!({"2":{"kind":"hops_field","fences":3}})
    );
    assert!(
        game.observation["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| event["operation"]["target"] != "fence-build")
    );
    assert_record_option(&mut game, HOPS, 0, &movement);
    game.restart();
    assert_replay(&mut game);
    undo_to(&mut game, &checkpoint, &record, "hops-undo-play");
    assert!(!game.owned(HOPS));
    assert_eq!(farm(&game.observation).empty_fields().len(), 1);
    assert_eq!(stock(&game.observation, "wood"), 3);
    assert_eq!(stock(&game.observation, "food"), food);

    let choice = play(&mut game, HOPS, &movement, "hops-play-final");
    pay_and_place(&mut game, HOPS, &choice, 3, "hops-final");
    drive_until(&mut game, &[], settled);
    turn(&mut game, 3, 0, &["sow_and_bake"]);
    assert_eq!(stock(&game.observation, "grain"), 1);
    assert!(farm(&game.observation).empty_fields().is_empty());
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["type"] != "place" || action["space"] != "sow_and_bake")
    );
    assert_record_option(&mut game, HOPS, 0, &movement);
    game.restart();
    assert_replay(&mut game);
}
