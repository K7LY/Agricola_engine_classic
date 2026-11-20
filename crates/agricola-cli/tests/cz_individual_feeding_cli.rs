#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, Deck};
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use std::time::Instant;
use support::Game;

const BIBLE: &str = "107022";
const WALL: &str = "107023";
const OCCUPATION_SPACE: &str = "p5_occupation_or_family_growth";
const QUIET_OCCUPATIONS: &[CardId] = &[CardId::Conservator, CardId::Carpenter, CardId::Thatcher];
const FILLER: &[&str] = &[
    "p5_build_room_or_traveling_players",
    "reed_bank",
    "p5_reed_stone_wood",
    "p5_wood_4",
    "forest",
    "fishing",
    "clay_pit",
    "p5_clay_3",
    "grain_seeds",
    "day_laborer",
];

struct Route {
    started: Instant,
    continuations: Cell<usize>,
}

impl Route {
    fn step(&self) {
        self.continuations.set(self.continuations.get() + 1);
        assert!(
            self.continuations.get() <= 1600,
            "first-harvest route exceeded 1600 continuation commands"
        );
        assert!(
            self.started.elapsed().as_secs() < 600,
            "first-harvest route exceeded ten minutes"
        );
    }
}

fn normal_deal() -> (u64, CardId) {
    for &id in QUIET_OCCUPATIONS {
        let metadata = cards::metadata(id);
        assert_eq!(metadata.deck, Some(Deck::E));
        assert!(metadata.min_players.is_none_or(|minimum| minimum <= 5));
        let occupation = cards::card(id).unwrap();
        assert_eq!(occupation.kind, cards::CardKind::Occupation);
        assert_eq!(occupation.prerequisite, cards::Prerequisite::None);
        assert!(occupation.additional_play_cost.is_empty());
        assert!(occupation.self_before_payment_receipt.is_empty());
        assert!(occupation.abilities.is_empty());
        assert!(cards::on_play(id, 2).unwrap().is_empty());
        assert!(occupation.modifiers.iter().all(|modifier| matches!(
            (id, modifier),
            (CardId::Conservator, cards::Modifier::DirectStoneRenovation)
                | (CardId::Carpenter, cards::Modifier::RoomBaseCost { .. })
                | (CardId::Thatcher, cards::Modifier::CostReduction { .. })
        )));
    }
    (0..4096)
        .find_map(|seed| {
            let setup = agricola_core::Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            [CardId::Bible, CardId::HungerWall]
                .iter()
                .all(|card| setup.hands[0].contains(card))
                .then_some(())?;
            QUIET_OCCUPATIONS
                .iter()
                .copied()
                .find(|card| setup.hands[0].contains(card))
                .map(|occupation| (seed, occupation))
        })
        .expect("a bounded ordinary E/Cz deal contains Bible, Hunger Wall and a quiet E occupation")
}

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn observe(game: &mut Game, viewer: usize) -> Value {
    let reply = game.request(json!({"id":"feeding-observe","method":"observe","player":viewer}));
    assert_eq!(reply["ok"], true);
    reply["result"].clone()
}

fn equal(left: &Value, right: &Value, context: &str) {
    assert!(left == right, "{context}");
}

fn reserved(round: u64, space: &str) -> bool {
    match round {
        1 => ["p5_clay_3", "starting_player", "clay_pit"].contains(&space),
        2 => ["forest", OCCUPATION_SPACE].contains(&space),
        3 => ["starting_player", "day_laborer"].contains(&space),
        4 => ["grain_seeds", "p5_clay_3"].contains(&space),
        _ => false,
    }
}

fn next_command(view: &Value) -> Option<Value> {
    let actions = view["legal_actions"].as_array()?;
    ["advance", "finish_timing", "choose_traveling_players", "finish_action"]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .cloned()
        .or_else(|| {
            let housing = &view["housing"];
            (!housing.is_null()).then(|| {
                json!({"type":"choose_housing","player":housing["player"],"plan":housing["recommended"]})
            })
        })
        .or_else(|| {
            let round = view["round"].as_u64()?;
            let player = view["current_player"].as_u64()?;
            let visitor_clay = round == 1 && player == 1 && stock(view, 1, "clay") == 0;
            actions.iter().find(|action| {
                action["type"] == "place"
                    && action["space"].as_str().is_some_and(|space| {
                        if visitor_clay {
                            space == "clay_pit"
                        } else {
                            FILLER.contains(&space) && !reserved(round, space)
                        }
                    })
            }).cloned()
        })
}

fn drive_until(game: &mut Game, started: &Route, stop: impl Fn(&Value) -> bool) {
    for _ in 0..1600 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        started.step();
        assert!(game.observation["round"].as_u64().unwrap() <= 4);
        let command = next_command(&game.observation).unwrap_or_else(|| {
            panic!(
                "feeding route stopped: round={}, phase={}, current={}, pending={}, lifecycle={}",
                game.observation["round"],
                game.observation["phase"],
                game.observation["current_player"],
                game.observation["pending"]["next_stage"],
                game.observation["lifecycle"]
            )
        });
        game.apply(command);
    }
    panic!("first-harvest route exceeded 1600 continuation commands");
}

fn turn(game: &mut Game, started: &Route, round: u8, used: usize) {
    drive_until(game, started, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == 0
            && settled(view)
            && view["players"][0]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|location| !location.is_null())
                .count()
                == used
    });
}

fn retry(game: &mut Game, viewer: usize, args: &[&str]) -> Value {
    let first = game.cli_for(viewer, args);
    game.observation = first["observation"].clone();
    game.observe_decision();
    let saved = fs::read(&game.save).unwrap();
    let durable: Value = serde_json::from_slice(&saved).unwrap();
    let id = args.windows(2).find(|pair| pair[0] == "--id").unwrap()[1];
    let entries: Vec<_> = durable["recovery_commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["id"] == id)
        .collect();
    assert_eq!(entries.len(), 1);
    let command = entries[0]["command"].clone();
    let request = json!({"id":id,"method":"apply","viewer":viewer,"command":command});
    let repeated = game.request(request.clone());
    assert_eq!(repeated["ok"], true);
    equal(
        &repeated["result"],
        &first,
        "serve retry changed the accepted response",
    );
    game.apply_id(id, command);
    game.restart();
    let restarted = game.request(request);
    assert_eq!(restarted["ok"], true);
    equal(
        &restarted["result"],
        &first,
        "restart retry changed the accepted response",
    );
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    first
}

fn reject(game: &mut Game, viewer: usize, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before: Vec<_> = (0..5).map(|seat| observe(game, seat)).collect();
    let reply = game.request(json!({"id":id,"method":"apply","viewer":viewer,"command":command}));
    assert_eq!(reply["ok"], false, "{id} was accepted");
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    for (viewer, before) in before.iter().enumerate() {
        equal(
            &observe(game, viewer),
            before,
            "rejected command changed a complete observation",
        );
    }
}

fn recovered_core(game: &Game) -> agricola_core::Game {
    let save: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let mut core = agricola_core::Game::with_decks(
        save["seed"].as_u64().unwrap(),
        save["starting_player"].as_u64().unwrap() as usize,
        serde_json::from_value(save["decks"].clone()).unwrap(),
    )
    .unwrap();
    for entry in save["recovery_commands"].as_array().unwrap() {
        assert_eq!(entry["source"], "human");
        core.apply(
            entry["id"].as_str().unwrap(),
            serde_json::from_value(entry["command"].clone()).unwrap(),
        )
        .unwrap();
    }
    core.validate().unwrap();
    core
}

fn checkpoint(game: &mut Game) -> Value {
    let core = recovered_core(game);
    let snapshot = serde_json::to_value(&core).unwrap();
    let restored: agricola_core::Game = serde_json::from_value(snapshot.clone()).unwrap();
    restored.validate().unwrap();
    equal(
        &serde_json::to_value(restored).unwrap(),
        &snapshot,
        "snapshot changed complete Core state",
    );
    for viewer in 0..5 {
        equal(
            &serde_json::to_value(core.observe(viewer).unwrap()).unwrap(),
            &observe(game, viewer),
            "recovery changed a complete viewer observation",
        );
    }
    game.restart();
    snapshot
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn assert_replay(game: &mut Game) -> Value {
    let saved = fs::read(&game.save).unwrap();
    let record = game.cli_for(0, &["record"]);
    let path = game.save.with_file_name("individual-feeding-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed.replay().unwrap();
    replayed.validate().unwrap();
    equal(
        &serde_json::to_value(replayed.record()).unwrap(),
        &record,
        "Core replay changed the public record",
    );
    for viewer in 0..5 {
        let live = without_undo_ui(observe(game, viewer));
        let replay = game.cli_for(viewer, &["replay"]);
        equal(
            &without_undo_ui(replay["observation"].clone()),
            &live,
            "CLI replay changed a complete observation",
        );
        equal(
            &replay["record"],
            &record,
            "CLI replay changed the complete public record",
        );
        equal(
            &game.cli_for(viewer, &["replay", "--record", path.to_str().unwrap()]),
            &replay,
            "external public record changed replay",
        );
        equal(
            &without_undo_ui(serde_json::to_value(replayed.observe(viewer).unwrap()).unwrap()),
            &live,
            "Core replay changed a complete observation",
        );
    }
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    record
}

fn play(game: &mut Game, started: &Route, card: &str, cost: Value, id: &str) {
    drive_until(game, started, |view| {
        view["pending"]["next_stage"] == "action_choice" && view["lifecycle"].is_null()
    });
    retry(
        game,
        0,
        &["choose-card", "--player", "0", "--card", card, "--id", id],
    );
    drive_until(game, started, |view| {
        view["pending"]["next_stage"] == "card_payment_body" && view["lifecycle"].is_null()
    });
    assert_eq!(game.observation["pending"]["card"]["payment"], cost);
    let before = observe(game, 0);
    retry(game, 0, &["advance", "--id", &format!("{id}-payment")]);
    for (good, amount) in cost.as_object().unwrap() {
        assert_eq!(
            stock(&observe(game, 0), 0, good),
            stock(&before, 0, good) - amount.as_u64().unwrap()
        );
    }
    drive_until(game, started, settled);
    let view = observe(game, 0);
    assert!(
        view["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .contains(&json!(card))
    );
    let bodies: Vec<_> = view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == card)
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["card"]["payment"], cost);
}

fn clay_feed(
    game: &mut Game,
    started: &Route,
    player: usize,
    worker: usize,
    food: u32,
    stored: u32,
) {
    let before = observe(game, player);
    let trace_start = before["lifecycle_trace"].as_array().unwrap().len();
    let option = before["feeding"]["clay_options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|option| option["worker"] == json!({"kind":"family","index":worker}))
        .unwrap();
    retry(
        game,
        player,
        &[
            "feed-with-clay",
            "--player",
            &player.to_string(),
            "--source",
            &option["source"].to_string(),
            "--worker",
            &option["worker"].to_string(),
            "--food",
            &food.to_string(),
            "--id",
            &format!("clay-feed-{player}"),
        ],
    );
    drive_until(game, started, |view| {
        view["lifecycle"]["subject"]["type"] == "card_storage_payment"
            && view["lifecycle"]["boundary"].is_null()
    });
    assert_eq!(
        stock(&observe(game, player), player, "clay"),
        stock(&before, player, "clay")
    );
    checkpoint(game);
    retry(
        game,
        player,
        &["advance", "--id", &format!("clay-payment-{player}")],
    );
    let paid = observe(game, player);
    assert_eq!(
        stock(&paid, player, "clay"),
        stock(&before, player, "clay") - 1
    );
    assert_eq!(stock(&paid, player, "food"), stock(&before, player, "food"));
    let storage = paid["cards"]["stored_goods"].as_array().unwrap();
    let wall = storage
        .iter()
        .find(|entry| entry["source"]["card"] == WALL)
        .unwrap();
    assert_eq!(wall["source"]["owner"], 0);
    assert_eq!(wall["source"], option["source"]);
    assert_eq!(wall["goods"], json!({"clay":stored}));
    if food > 0 {
        drive_until(game, started, |view| {
            view["lifecycle"]["operation"]["target"] == "goods-pay"
                && view["lifecycle"]["subject"].is_null()
                && view["lifecycle"]["boundary"].is_null()
        });
        retry(
            game,
            player,
            &["advance", "--id", &format!("food-payment-{player}")],
        );
        assert_eq!(
            stock(&observe(game, player), player, "food"),
            stock(&before, player, "food") - u64::from(food)
        );
    }
    drive_until(game, started, |view| {
        view["feeding"]["player"] == player + 1
    });
    let after = observe(game, player);
    let events = &after["lifecycle_trace"].as_array().unwrap()[trace_start..];
    let payments: Vec<_> = events
        .iter()
        .filter(|event| {
            event["boundary"].is_null() && event["result"]["type"] == "hunger_wall_payment"
        })
        .collect();
    assert_eq!(payments.len(), 1);
    assert_eq!(payments[0]["actor"], player);
    assert_eq!(payments[0]["result"]["source"], option["source"]);
    assert_eq!(payments[0]["result"]["person"], option["worker"]);
    assert!(
        events
            .iter()
            .all(|event| event["operation"]["target"] != "goods-receive")
    );
    assert_eq!(
        after["players"][player]["begging"],
        before["players"][player]["begging"]
    );
}

#[test]
fn bible_and_hunger_wall_normal_deal_real_costs_personal_clay_retry_replay_and_last_undo() {
    let started = Route {
        started: Instant::now(),
        continuations: Cell::new(0),
    };
    let (seed, occupation) = normal_deal();
    let mut game = Game::new_with_decks(seed, "e,cz");
    turn(&mut game, &started, 1, 0);
    game.place("p5_clay_3");
    turn(&mut game, &started, 1, 1);
    assert_eq!(stock(&game.observation, 0, "clay"), 3);
    game.place("starting_player");
    play(&mut game, &started, WALL, json!({"clay":3}), "play-wall");
    turn(&mut game, &started, 2, 0);
    game.place("forest");
    turn(&mut game, &started, 2, 1);
    game.place(OCCUPATION_SPACE);
    play(
        &mut game,
        &started,
        &occupation.to_string(),
        json!({"food":1}),
        "play-occupation",
    );
    turn(&mut game, &started, 3, 0);
    game.place("starting_player");
    play(&mut game, &started, BIBLE, json!({"wood":1}), "play-bible");
    turn(&mut game, &started, 3, 1);
    game.place("day_laborer");
    turn(&mut game, &started, 4, 0);
    game.place("grain_seeds");
    turn(&mut game, &started, 4, 1);
    game.place("p5_clay_3");
    drive_until(&mut game, &started, |view| view["feeding"]["player"] == 0);
    let feeding = observe(&mut game, 0);
    assert_eq!(feeding["feeding"]["required"], 3);
    assert_eq!(
        feeding["feeding"]["members"],
        json!([
            {"worker":{"kind":"family","index":0},"food":1},
            {"worker":{"kind":"family","index":1},"food":2},
        ])
    );
    let option = &feeding["feeding"]["clay_options"][0];
    assert_eq!(option["worker"], json!({"kind":"family","index":1}));
    let valid = json!({"type":"feed_with_clay","player":0,"source":option["source"],"worker":option["worker"],"food":1});
    let mut wrong_actor = valid.clone();
    wrong_actor["player"] = json!(1);
    reject(&mut game, 1, "clay-wrong-actor", wrong_actor);
    let mut forged_source = valid.clone();
    forged_source["source"]["activation_event_id"] = json!(u64::MAX);
    reject(&mut game, 0, "clay-forged-source", forged_source);
    let mut wrong_owner = valid.clone();
    wrong_owner["source"]["owner"] = json!(1);
    reject(&mut game, 0, "clay-wrong-owner", wrong_owner);
    for (id, worker) in [("clay-one-food", 0), ("clay-missing-person", 99)] {
        let mut unavailable = valid.clone();
        unavailable["worker"]["index"] = json!(worker);
        reject(&mut game, 0, id, unavailable);
    }
    let core = recovered_core(&game);
    let public = json!({"type":"feed_with_clay","player":0,"source_owner":0,
        "source_card":WALL,"worker":{"kind":"family","index":1},"food":1});
    let decision: agricola_core::RecordDecision = serde_json::from_value(public.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(decision.resolve(&core).unwrap()).unwrap(),
        valid
    );
    for (field, value) in [
        ("player", json!(1)),
        ("source_owner", json!(1)),
        ("source_card", json!(BIBLE)),
        ("worker", json!({"kind":"family","index":0})),
        ("food", json!(2)),
    ] {
        let mut unavailable = public.clone();
        unavailable[field] = value;
        let decision: agricola_core::RecordDecision = serde_json::from_value(unavailable).unwrap();
        assert!(
            decision.resolve(&core).is_err(),
            "unavailable public {field} resolved"
        );
    }
    checkpoint(&mut game);
    clay_feed(&mut game, &started, 0, 1, 1, 1);
    let before_visitor = checkpoint(&mut game);
    assert!(stock(&observe(&mut game, 1), 1, "clay") >= 1);
    clay_feed(&mut game, &started, 1, 0, 2, 2);
    checkpoint(&mut game);
    let record = assert_replay(&mut game);
    let decisions: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "feed_with_clay")
        .collect();
    assert_eq!(decisions.len(), 2);
    for (player, decision) in decisions.iter().enumerate() {
        assert_eq!(
            decision["command"],
            json!({
                "type":"feed_with_clay","player":player,"source_owner":0,"source_card":WALL,
                "worker":{"kind":"family","index":if player == 0 {1} else {0}},
                "food":if player == 0 {1} else {2},
            })
        );
    }
    retry(
        &mut game,
        1,
        &["undo", "--player", "1", "--id", "last-clay-undo"],
    );
    let after_undo = checkpoint(&mut game);
    equal(
        &after_undo["state"],
        &before_visitor["state"],
        "last real Undo changed the prior complete state",
    );
}
