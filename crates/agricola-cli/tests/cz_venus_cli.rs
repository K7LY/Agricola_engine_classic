#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, Deck};
use agricola_core::farm::Farm;
use agricola_core::{Command, Good};
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use support::Game;

const OWNER: usize = 0;
const VENUS: &str = "107021";
const MINOR: &str = "101015";
const GROWTH: &str = "family_growth_then_minor";
const PLAN: [[&str; 2]; 5] = [
    ["p5_clay_3", "starting_player"],
    ["p5_wood_4", "reed_bank"],
    ["p5_wood_4", "reed_bank"],
    ["reed_bank", "build_rooms_or_stables"],
    [GROWTH, "day_laborer"],
];
const FILLER: &[&str] = &[
    "grain_seeds",
    "day_laborer",
    "forest",
    "clay_pit",
    "fishing",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
    "p5_clay_3",
    "p5_wood_4",
    "reed_bank",
    "plow_field",
];

struct Route {
    commands: Cell<usize>,
}

impl Route {
    fn step(&self) {
        self.commands.set(self.commands.get() + 1);
        assert!(
            self.commands.get() <= 2000,
            "Venus route exceeded 2000 commands"
        );
    }
}

fn normal_seed() -> u64 {
    let minor = cards::card(CardId::BakingTray).unwrap();
    assert_eq!(CardId::BakingTray.to_string(), MINOR);
    assert_eq!(cards::metadata(CardId::BakingTray).deck, Some(Deck::E));
    assert_eq!(minor.kind, cards::CardKind::MinorImprovement);
    assert_eq!(minor.prerequisite, cards::Prerequisite::None);
    assert_eq!(minor.printed_points, 0);
    assert_eq!(
        minor.cost,
        cards::CardCost::Resources {
            goods: [(Good::Wood, 1)].into_iter().collect(),
        }
    );
    assert!(minor.additional_play_cost.is_empty());
    assert!(minor.self_before_payment_receipt.is_empty());
    assert!(minor.abilities.is_empty());
    assert_eq!(minor.modifiers.len(), 2);
    assert!(minor.modifiers.iter().all(|modifier| matches!(
        modifier,
        cards::Modifier::MinorImprovementPermission { .. }
            | cards::Modifier::ChooseResourceReduction { .. }
    )));
    assert!(cards::on_play(CardId::BakingTray, 5).unwrap().is_empty());
    let venus = cards::card(CardId::VenusFigure).unwrap();
    assert_eq!(
        venus.cost,
        cards::CardCost::Resources {
            goods: [(Good::Clay, 2)].into_iter().collect(),
        }
    );
    (0..512)
        .find(|&seed| {
            let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::Cz])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            setup.hands[OWNER].contains(&CardId::VenusFigure)
                && setup.hands[OWNER].contains(&CardId::BakingTray)
                && setup.round_order[4] == GROWTH
        })
        .expect("a bounded ordinary E/Cz deal contains Venus, Baking Tray and round-five growth")
}

fn stable(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn stock(view: &Value, good: &str) -> u64 {
    view["players"][OWNER]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn farm(view: &Value) -> Farm {
    serde_json::from_value(view["players"][OWNER]["farm"].clone()).unwrap()
}

fn observe(game: &mut Game, viewer: usize) -> Value {
    let reply = game.request(json!({"id":"venus-observe","method":"observe","player":viewer}));
    assert_eq!(reply["ok"], true);
    reply["result"].clone()
}

fn equal(left: &Value, right: &Value, context: &str) {
    assert!(left == right, "{context}");
}

fn summary(view: &Value) -> Value {
    json!({"round":view["round"],"phase":view["phase"],"decision":view["decision_player"],
        "space":view["pending"]["space"],"stage":view["pending"]["next_stage"],
        "lifecycle":view["lifecycle"],"timing":view["timing"]})
}

fn reserved(round: usize, space: &str) -> bool {
    PLAN[round - 1].contains(&space) || round == 1 && ["p5_wood_4", "reed_bank"].contains(&space)
}

fn next_command(view: &Value) -> Option<Value> {
    let actions = view["legal_actions"].as_array()?;
    ["advance", "finish_timing", "choose_traveling_players", "finish_action"]
        .iter()
        .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        .cloned()
        .or_else(|| actions.iter().find(|action| {
            action["type"] == "choose_family_growth_destination" && action["destination"] == "supply"
        }).cloned())
        .or_else(|| actions.iter().find(|action| action["type"] == "feed" && action["food"] == 0).cloned())
        .or_else(|| {
            let housing = &view["housing"];
            (!housing.is_null()).then(|| {
                json!({"type":"choose_housing","player":housing["player"],"plan":housing["recommended"]})
            })
        })
        .or_else(|| actions.iter().find(|action| {
            action["type"] == "choose_farm"
                && action["plan"]["type"] == "plow"
                && action["plan"]["cells"].as_array().is_some_and(|cells| cells.len() == 1)
        }).cloned())
        .or_else(|| {
            let round = view["round"].as_u64()? as usize;
            let player = view["current_player"].as_u64()? as usize;
            let worker = view["worker_availability"][player].as_array()?.iter()
                .position(|worker| worker["kind"] == "available")?;
            let planned = (player == OWNER).then(|| PLAN[round - 1][worker]);
            let spaces: Vec<_> = planned.map_or_else(
                || FILLER.iter().copied().filter(|space| !reserved(round, space)).collect(),
                |space| vec![space],
            );
            spaces.into_iter().find_map(|space| actions.iter().find(|action| {
                action["type"] == "place" && action["worker"] == worker && action["space"] == space
            })).cloned()
        })
}

fn drive_until(game: &mut Game, route: &Route, goal: &str, stop: impl Fn(&Value) -> bool) {
    loop {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        route.step();
        assert!(game.observation["round"].as_u64().unwrap() <= 5);
        let command = next_command(&game.observation).unwrap_or_else(|| {
            panic!(
                "Venus route stopped before {goal}: {}",
                summary(&game.observation)
            )
        });
        game.apply(command);
    }
}

fn turn(game: &mut Game, route: &Route, round: u8, used: usize) {
    drive_until(game, route, "planned owner turn", |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == OWNER
            && stable(view)
            && view["players"][OWNER]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|space| !space.is_null())
                .count()
                == used
    });
}

fn at_stage(game: &mut Game, route: &Route, stage: &str) {
    drive_until(game, route, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}

fn retry(game: &mut Game, args: &[&str]) -> Value {
    let first = game.cli_for(OWNER, args);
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
    let request = json!({"id":id,"method":"apply","viewer":OWNER,"command":command});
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
            "rejection changed a complete observation",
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
        &serde_json::to_value(&restored).unwrap(),
        &snapshot,
        "roundtrip changed the complete Core game",
    );
    equal(
        &serde_json::to_value(core.record()).unwrap(),
        &game.cli_for(OWNER, &["record"]),
        "recovery changed the complete public record",
    );
    for viewer in 0..5 {
        equal(
            &serde_json::to_value(core.observe(viewer).unwrap()).unwrap(),
            &observe(game, viewer),
            "recovery changed a complete viewer observation",
        );
    }
    game.restart();
    equal(
        &serde_json::to_value(recovered_core(game)).unwrap(),
        &snapshot,
        "restart changed the complete Core game",
    );
    snapshot
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn assert_replay(game: &mut Game) -> Value {
    let saved = fs::read(&game.save).unwrap();
    let record = game.cli_for(OWNER, &["record"]);
    let wire = serde_json::to_string(&record).unwrap();
    for private_id in [
        "instance_id",
        "activation_event_id",
        "source_activation_event_id",
    ] {
        assert!(
            !wire.contains(private_id),
            "public decisions contain a private activation ID"
        );
    }
    let path = game.save.with_file_name("venus-public-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed.replay().unwrap();
    replayed.validate().unwrap();
    equal(
        &serde_json::to_value(replayed.record()).unwrap(),
        &record,
        "Core replay changed the complete public record",
    );
    let mut core =
        agricola_core::Game::with_decks(typed.seed, typed.starting_player, typed.decks.clone())
            .unwrap();
    let mut next_id = 0;
    for entry in typed.commands.iter().map(Some).chain(std::iter::once(None)) {
        while core.automatic_advance_available() {
            core.apply_bot(&format!("venus-public-replay-{next_id}"), Command::Advance)
                .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("venus-public-replay-{next_id}"), command)
                .unwrap();
            next_id += 1;
        }
    }
    core.validate().unwrap();
    equal(
        &serde_json::to_value(&core).unwrap()["state"],
        &serde_json::to_value(recovered_core(game)).unwrap()["state"],
        "public decisions changed the complete state",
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

fn births(view: &Value) -> Vec<&Value> {
    view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "family_grow_body")
        .collect()
}

fn venus_choice(view: &Value, activation: &Value) -> Option<Value> {
    view["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_effect"
                && command["player"] == OWNER
                && command["key"]["kind"] == "ability"
                && command["key"]["instance_id"] == *activation
        })
        .cloned()
}

fn play(game: &mut Game, route: &Route, card: &str, payment: Value, label: &str) -> Value {
    at_stage(game, route, "action_choice");
    retry(
        game,
        &[
            "choose-card",
            "--player",
            "0",
            "--card",
            card,
            "--id",
            &format!("{label}-choose"),
        ],
    );
    at_stage(game, route, "card_payment_body");
    assert_eq!(game.observation["pending"]["card"]["payment"], payment);
    let before = observe(game, OWNER);
    retry(game, &["advance", "--id", &format!("{label}-payment")]);
    for (good, amount) in payment.as_object().unwrap() {
        assert_eq!(
            stock(&observe(game, OWNER), good),
            stock(&before, good) - amount.as_u64().unwrap()
        );
    }
    at_stage(game, route, "card_body");
    retry(game, &["advance", "--id", &format!("{label}-body")]);
    let played = observe(game, OWNER);
    let bodies: Vec<_> = played["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["stage"] == "card_body" && event["card"]["card"] == card)
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["card"]["payment"], payment);
    bodies[0]["operation"]["event_id"].clone()
}

#[test]
fn venus_normal_e_cz_real_clay_two_rooms_two_births_one_minor_retry_replay_and_last_undo() {
    let route = Route {
        commands: Cell::new(0),
    };
    let seed = normal_seed();
    assert_eq!(seed, 237);
    let mut game = Game::new_with_decks(seed, "e,cz");
    let opening = observe(&mut game, OWNER);
    let private: Vec<_> = opening["cards"]["hand"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| ![Some(VENUS), Some(MINOR)].contains(&card.as_str()))
        .cloned()
        .collect();
    let foreign_hands: Vec<_> = (1..5)
        .map(|viewer| observe(&mut game, viewer)["cards"]["hand"].clone())
        .collect();
    turn(&mut game, &route, 1, 0);
    game.place("p5_clay_3");
    turn(&mut game, &route, 1, 1);
    assert_eq!(stock(&game.observation, "clay"), 3);
    game.place("starting_player");
    let activation = play(&mut game, &route, VENUS, json!({"clay":2}), "venus");
    assert_eq!(stock(&game.observation, "clay"), 1);
    drive_until(&mut game, &route, "paid Venus completed", stable);
    assert_eq!(births(&game.observation).len(), 0);
    checkpoint(&mut game);

    turn(&mut game, &route, 4, 1);
    let building = observe(&mut game, OWNER);
    assert_eq!(stock(&building, "wood"), 12);
    assert_eq!(stock(&building, "reed"), 4);
    assert_eq!(farm(&building).room_count(), 2);
    game.place("build_rooms_or_stables");
    at_stage(&mut game, &route, "action_choice");
    let rooms = json!({"type":"build","rooms":[2,3],"stables":[]});
    let costs = json!([{"kind":"ordinary"},{"kind":"ordinary"}]);
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| {
                command["type"] == "choose_farm"
                    && command["plan"] == rooms
                    && command["room_costs"] == costs
            })
    );
    retry(
        &mut game,
        &[
            "farm",
            "--player",
            "0",
            "--plan",
            &rooms.to_string(),
            "--room-costs",
            &costs.to_string(),
            "--id",
            "venus-two-rooms",
        ],
    );
    for room in 0..2 {
        at_stage(&mut game, &route, "payment_body");
        assert_eq!(stock(&game.observation, "wood"), 12 - room * 5);
        assert_eq!(stock(&game.observation, "reed"), 4 - room * 2);
        assert_eq!(farm(&game.observation).room_count(), 2 + room as usize);
        retry(
            &mut game,
            &["advance", "--id", &format!("venus-room-{room}-payment")],
        );
        assert_eq!(stock(&game.observation, "wood"), 7 - room * 5);
        assert_eq!(stock(&game.observation, "reed"), 2 - room * 2);
        at_stage(&mut game, &route, "farm_body");
        assert_eq!(farm(&game.observation).room_count(), 2 + room as usize);
        retry(
            &mut game,
            &["advance", "--id", &format!("venus-room-{room}-body")],
        );
        assert_eq!(farm(&game.observation).room_count(), 3 + room as usize);
    }
    assert_eq!(stock(&game.observation, "wood"), 2);
    assert_eq!(stock(&game.observation, "reed"), 0);
    assert_eq!(farm(&game.observation).room_count(), 4);
    let room_payments: Vec<_> = game.observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "payment_body"
                && event["actor"] == OWNER
                && event["space"] == "build_rooms_or_stables"
        })
        .collect();
    assert_eq!(room_payments.len(), 2);
    assert_ne!(
        room_payments[0]["operation"]["event_id"],
        room_payments[1]["operation"]["event_id"]
    );
    for (index, payment) in room_payments.iter().enumerate() {
        assert_eq!(
            payment["farm"]["plan"],
            json!({"type":"build","rooms":[2+index],"stables":[]})
        );
        assert_eq!(payment["farm"]["cost"], json!({"wood":5,"reed":2}));
    }

    turn(&mut game, &route, 5, 0);
    let before_growth = checkpoint(&mut game);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    let before_record = game.cli_for(OWNER, &["record"]);
    retry(
        &mut game,
        &[
            "place",
            "--player",
            "0",
            "--worker",
            "0",
            "--space",
            GROWTH,
            "--id",
            "venus-place-growth",
        ],
    );
    at_stage(&mut game, &route, "family_grow_body");
    retry(&mut game, &["advance", "--id", "venus-first-birth-body"]);
    let first_after = observe(&mut game, OWNER);
    assert_eq!(first_after["pending"]["next_stage"], "family_grow_after");
    assert_eq!(
        first_after["players"][OWNER]["workers"],
        json!([GROWTH, null, GROWTH])
    );
    assert_eq!(first_after["players"][OWNER]["newborns"], json!([2]));
    assert_eq!(births(&first_after).len(), 1);
    checkpoint(&mut game);
    drive_until(&mut game, &route, "Venus after-birth reaction", |view| {
        venus_choice(view, &activation).is_some()
    });
    checkpoint(&mut game);
    let offer = observe(&mut game, OWNER);
    let choice = venus_choice(&offer, &activation).unwrap();
    assert_eq!(offer["timing"]["operation"]["target"], "family-growth");
    assert_eq!(offer["timing"]["boundary"], "after");
    let mut wrong_actor = choice.clone();
    wrong_actor["player"] = json!(1);
    reject(&mut game, 1, "venus-wrong-actor", wrong_actor);
    let mut stale_source = choice.clone();
    stale_source["key"]["instance_id"] = json!(u64::MAX);
    reject(&mut game, OWNER, "venus-stale-activation", stale_source);
    let public = json!({"type":"choose_effect","player":OWNER,"effect":{"kind":"ability","source_card":VENUS,"ability_index":0}});
    let decision: agricola_core::RecordDecision = serde_json::from_value(public.clone()).unwrap();
    equal(
        &serde_json::to_value(decision.resolve(&recovered_core(&game)).unwrap()).unwrap(),
        &choice,
        "public Venus source did not resolve the actual activation",
    );
    retry(
        &mut game,
        &[
            "choose-effect",
            "--player",
            "0",
            "--key",
            &choice["key"].to_string(),
            "--id",
            "venus-second-birth-reaction",
        ],
    );
    at_stage(&mut game, &route, "family_grow_before");
    assert_eq!(births(&game.observation).len(), 1);
    let reaction = checkpoint(&mut game);
    let original = reaction["state"]["timing_frames"]
        .as_array()
        .unwrap()
        .iter()
        .find(|frame| frame["window"]["event_id"] == offer["timing"]["operation"]["event_id"])
        .unwrap();
    equal(
        &original["window"]["in_flight"],
        &choice["key"],
        "Venus reaction left its original birth window",
    );
    retry(&mut game, &["advance", "--id", "venus-second-birth-before"]);
    assert_eq!(
        game.observation["pending"]["next_stage"],
        "family_grow_body"
    );
    checkpoint(&mut game);
    reject(
        &mut game,
        1,
        "venus-forged-second-body",
        json!({"type":"advance","player":1,"count":4}),
    );
    retry(&mut game, &["advance", "--id", "venus-second-birth-body"]);
    let second_after = observe(&mut game, OWNER);
    assert_eq!(second_after["pending"]["next_stage"], "family_grow_after");
    assert_eq!(
        second_after["players"][OWNER]["workers"],
        json!([GROWTH, null, GROWTH, GROWTH])
    );
    assert_eq!(second_after["players"][OWNER]["newborns"], json!([2, 3]));
    assert_eq!(farm(&second_after).room_count(), 4);
    for worker in [2, 3] {
        assert_eq!(
            second_after["worker_availability"][OWNER][worker],
            json!({"kind":"placed","space":GROWTH})
        );
    }
    let second_checkpoint = checkpoint(&mut game);
    let second_core: agricola_core::Game = serde_json::from_value(second_checkpoint).unwrap();
    for worker in [2, 3] {
        assert!(
            !second_core
                .worker_availability(OWNER, worker)
                .unwrap()
                .is_available()
        );
    }
    let growths = births(&second_after);
    assert_eq!(growths.len(), 2);
    assert_ne!(
        growths[0]["operation"]["event_id"],
        growths[1]["operation"]["event_id"]
    );
    equal(
        &growths[0]["action_cause"],
        &growths[1]["action_cause"],
        "Venus second birth changed the original cause",
    );
    assert_eq!(growths[0]["action_cause"]["player"], OWNER);
    assert_eq!(growths[0]["space"], GROWTH);
    for (index, origin) in [
        json!({"kind":"action_space"}),
        json!({"kind":"card_effect","source":VENUS}),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(growths[index]["actor"], OWNER);
        assert_eq!(growths[index]["operation"]["target"], "family-growth");
        assert_eq!(
            growths[index]["family"],
            json!({"reed_hut_admission":null,"before_count":2+index,"after_count":3+index,"newborn_workers":[2+index],"origin":origin,"requires_room":true})
        );
    }

    at_stage(&mut game, &route, "action_choice");
    assert_eq!(game.observation["pending"]["space"], GROWTH);
    assert_eq!(
        game.observation["pending"]["action_event_id"],
        growths[0]["action_cause"]["action_event_id"]
    );
    assert!(venus_choice(&game.observation, &activation).is_none());
    reject(&mut game, OWNER, "venus-cannot-recurse", choice);
    checkpoint(&mut game);
    play(
        &mut game,
        &route,
        MINOR,
        json!({"wood":1}),
        "venus-single-minor",
    );
    assert_eq!(stock(&game.observation, "wood"), 1);
    drive_until(
        &mut game,
        &route,
        "original growth and one minor completed",
        stable,
    );
    let complete = observe(&mut game, OWNER);
    assert_eq!(complete["current_player"], 1);
    assert_eq!(births(&complete).len(), 2);
    assert_eq!(
        complete["players"][OWNER]["workers"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let trace = complete["trace"].as_array().unwrap();
    let cause = &growths[0]["action_cause"];
    assert_eq!(
        trace
            .iter()
            .filter(|event| event["stage"] == "worker_place_body"
                && event["work_turn"]["event_id"] == cause["work_turn_event_id"])
            .count(),
        1,
        "Venus duplicated worker placement"
    );
    for stage in ["action_use_before", "action_use_after"] {
        assert_eq!(
            trace
                .iter()
                .filter(|event| event["stage"] == stage
                    && event["operation"]["event_id"] == cause["action_event_id"])
                .count(),
            1,
            "Venus duplicated the original {stage}"
        );
    }
    assert_eq!(
        trace
            .iter()
            .filter(|event| event["stage"] == "card_body" && event["action_cause"] == *cause)
            .count(),
        1
    );
    for viewer in 1..5 {
        let foreign = observe(&mut game, viewer);
        equal(
            &foreign["cards"]["hand"],
            &foreign_hands[viewer - 1],
            "growth changed another player's hand",
        );
        for card in &private {
            assert!(
                !foreign.to_string().contains(card.as_str().unwrap()),
                "foreign observation exposed an unplayed private identity"
            );
        }
    }
    let complete_snapshot = checkpoint(&mut game);
    let uses: Vec<_> = complete_snapshot["state"]["source_ability_uses"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|usage| {
            usage["use_key"] == json!({"kind":"physical","activation_event_id":activation})
        })
        .collect();
    assert!(
        uses.is_empty(),
        "Venus must not install a work-turn use cap"
    );
    let record = assert_replay(&mut game);
    let commands = record["commands"].as_array().unwrap();
    let choices: Vec<_> = commands
        .iter()
        .filter(|entry| entry["command"]["type"] == "choose_effect")
        .collect();
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0]["command"], public);
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry["command"]["type"] == "choose_card"
                && entry["command"]["card"] == MINOR)
            .count(),
        1
    );
    assert_eq!(complete["undo_available_for"], OWNER);
    retry(
        &mut game,
        &["undo", "--player", "0", "--id", "venus-last-growth-undo"],
    );
    let undone = checkpoint(&mut game);
    equal(
        &undone["state"],
        &before_growth["state"],
        "last Undo changed the complete pre-growth state",
    );
    equal(
        &game.cli_for(OWNER, &["record"]),
        &before_record,
        "last Undo retained growth or minor decisions",
    );
    for (viewer, before) in before_views.iter().enumerate() {
        equal(
            &without_undo_ui(observe(&mut game, viewer)),
            before,
            "last Undo changed a complete pre-growth observation",
        );
    }
}
