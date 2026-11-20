#[allow(dead_code)]
mod support;

use agricola_core::Command;
use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use std::time::Instant;
use support::Game;

const OWNER: usize = 2;
const SEED_MASTER: &str = "108049";
const JACK: &str = "107003";
const FILLER: &[&str] = &[
    "day_laborer",
    "clay_pit",
    "fishing",
    "p5_reed_stone_wood",
    "p5_clay_3",
    "p5_wood_4",
    "reed_bank",
    "plow_field",
    "p5_build_room_or_traveling_players",
];

fn stable(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}
fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}
fn observe(game: &mut Game, viewer: usize) -> Value {
    let reply =
        game.request(json!({"id":"g-occupation-observe","method":"observe","player":viewer}));
    assert_eq!(reply["ok"], true);
    reply["result"].clone()
}
fn equal(left: &Value, right: &Value, context: &str) {
    assert!(left == right, "{context}");
}
fn next_command(view: &Value) -> Option<Value> {
    let actions = view["legal_actions"].as_array()?;
    ["advance","finish_timing","finish_action","choose_traveling_players"].iter()
        .find_map(|kind|actions.iter().find(|action|action["type"]==*kind)).cloned()
        .or_else(|| {
            let choices = view["timing"]["choices"].as_array()?;
            let choice = choices.iter().find(|choice| choice["execution"] == "mandatory")?;
            actions.iter().find(|action| action["type"] == "choose_effect" && action["key"] == choice["key"]).cloned()
        })
        .or_else(||actions.iter().find(|action|action["type"]=="choose_family_growth_destination" && action["destination"]=="supply").cloned())
        .or_else(|| {
            let housing=&view["housing"];
            (!housing.is_null()).then(||json!({"type":"choose_housing","player":housing["player"],"plan":housing["recommended"]}))
        })
        .or_else(||actions.iter().find(|action|action["type"]=="choose_farm" && action["plan"]["type"]=="plow" && action["plan"]["cells"].as_array().is_some_and(|cells|cells.len()==1)).cloned())
        .or_else(||{
            let player=view["current_player"].as_u64()? as usize;
            let worker=view["worker_availability"][player].as_array()?.iter().position(|worker|worker["kind"]=="available")?;
            FILLER.iter().find_map(|space| actions.iter().find(|action|action["type"]=="place" && action["player"]==player && action["worker"]==worker && action["space"]==*space)).cloned()
        })
}
fn drive_until(game: &mut Game, goal: &str, stop: impl Fn(&Value) -> bool) {
    let started = Instant::now();
    for _ in 0..1600 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(
            started.elapsed().as_secs() < 300,
            "G occupation route timed out before {goal}"
        );
        assert!(
            game.observation["round"].as_u64().unwrap() <= 2,
            "G occupation route passed round2 before {goal}"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("G occupation route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("G occupation route exceeded its command bound before {goal}");
}
fn at_stage(game: &mut Game, stage: &str) {
    drive_until(game, stage, |view| {
        view["pending"]["next_stage"] == stage && view["lifecycle"].is_null()
    });
}
fn at_conversion_body(game: &mut Game) {
    drive_until(game, "actual card conversion Body", |view| {
        view["lifecycle"]["subject"]["type"] == "card_conversion"
            && view["lifecycle"]["boundary"].is_null()
    });
}
fn finish(game: &mut Game) {
    drive_until(game, "completed real action", stable);
}
fn place(game: &mut Game, player: usize, worker: usize, space: &str, id: &str) {
    apply_cli(
        game,
        player,
        &[
            "place",
            "--player",
            &player.to_string(),
            "--worker",
            &worker.to_string(),
            "--space",
            space,
            "--id",
            id,
        ],
    );
}
fn play(game: &mut Game, player: usize, card: &str, payment: Value, label: &str) {
    at_stage(game, "action_choice");
    apply_cli(
        game,
        player,
        &[
            "choose-card",
            "--player",
            &player.to_string(),
            "--card",
            card,
            "--id",
            &format!("{label}-choose"),
        ],
    );
    if payment.as_object().unwrap().is_empty() {
        at_stage(game, "card_body");
        equal(
            &game.observation["pending"]["card"]["payment"],
            &payment,
            "free occupation acquired a payment",
        );
    } else {
        at_stage(game, "card_payment_body");
        equal(
            &game.observation["pending"]["card"]["payment"],
            &payment,
            "ordinary occupation fee changed",
        );
        apply_cli(
            game,
            player,
            &["advance", "--id", &format!("{label}-payment")],
        );
        at_stage(game, "card_body");
    }
    apply_cli(game, player, &["advance", "--id", &format!("{label}-body")]);
    finish(game);
}

fn apply_cli(game: &mut Game, player: usize, args: &[&str]) {
    game.cli_apply_for(player, args);
    game.restart();
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before: Vec<_> = (0..5).map(|viewer| observe(game, viewer)).collect();
    let reply = game.request(json!({"id":id,"method":"apply","viewer":OWNER,"command":command}));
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
        &serde_json::to_value(restored).unwrap(),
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
            "recovery changed a complete observation",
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
        "lease_event_id",
        "jack_activation_event_id",
    ] {
        assert!(
            !wire.contains(private_id),
            "public decisions contain a private activation ID"
        );
    }
    let path = game.save.with_file_name("g-occupation-public-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed.replay().unwrap();
    replayed.validate().unwrap();
    equal(
        &serde_json::to_value(replayed.record()).unwrap(),
        &record,
        "Core replay changed the complete public record",
    );

    // ReplayResult hides its Game, so use public commands to compare every state field.
    let mut core =
        agricola_core::Game::with_decks(typed.seed, typed.starting_player, typed.decks.clone())
            .unwrap();
    let mut next_id = 0;
    for entry in typed.commands.iter().map(Some).chain(std::iter::once(None)) {
        while core.automatic_advance_available() {
            core.apply_bot(
                &format!("g-occupation-public-replay-{next_id}"),
                Command::Advance,
            )
            .unwrap();
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry.command.resolve(&core).unwrap();
            core.apply_bot(&format!("g-occupation-public-replay-{next_id}"), command)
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

fn turn(game: &mut Game, player: usize, round: u8, used: usize) {
    drive_until(game, "settled person turn", |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == player
            && stable(view)
            && view["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|worker| !worker.is_null())
                .count()
                == used
    });
}

fn normal_deal(card: CardId) -> Game {
    let seed = (0..1024)
        .find(|&seed| {
            agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::G])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap()
                .hands[OWNER]
                .contains(&card)
        })
        .expect("bounded natural E+G deal containing the occupation in the starting seat");
    Game::new_with_decks_and_starting_player(seed, "e,g", OWNER)
}

fn retry_command(game: &mut Game, player: usize, id: &str, command: Value) -> Value {
    let request = json!({"id":id,"method":"apply","viewer":player,"command":command});
    let first = game.request(request.clone());
    assert_eq!(first["ok"], true, "observed conversion command was refused");
    let saved = fs::read(&game.save).unwrap();
    let repeated = game.request(request.clone());
    equal(
        &repeated,
        &first,
        "serve retry changed the accepted conversion response",
    );
    game.apply_id(id, command);
    game.restart();
    equal(
        &game.request(request),
        &first,
        "restart retry changed the accepted conversion response",
    );
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    first["result"].clone()
}

fn conversion(view: &Value, recipe: usize) -> Option<Value> {
    view["legal_actions"]
        .as_array()?
        .iter()
        .find(|command| {
            command["type"] == "convert_card"
                && command["card"] == SEED_MASTER
                && command["recipe_index"] == recipe
                && command["units"] == 1
        })
        .cloned()
}

fn convert(game: &mut Game, player: usize, command: Value, label: &str) {
    retry_command(game, player, &format!("{label}-choose"), command);
    at_conversion_body(game);
    checkpoint(game);
    apply_cli(game, player, &["advance", "--id", &format!("{label}-body")]);
    finish(game);
}

fn last_undo(
    game: &mut Game,
    player: usize,
    state: &Value,
    record: &Value,
    views: &[Value],
    id: &str,
) {
    apply_cli(
        game,
        player,
        &["undo", "--player", &player.to_string(), "--id", id],
    );
    let undone = checkpoint(game);
    equal(
        &undone["state"],
        &state["state"],
        "last Undo changed the complete preceding state",
    );
    equal(
        &game.cli_for(OWNER, &["record"]),
        record,
        "last Undo changed the preceding full public record",
    );
    for (viewer, expected) in views.iter().enumerate() {
        equal(
            &without_undo_ui(observe(game, viewer)),
            expected,
            "last Undo changed a complete observation",
        );
    }
}

#[test]
fn seed_master_natural_paid_play_inventory_recipes_atomic_food_and_strict_replay_before_last_undo()
{
    let mut game = normal_deal(CardId::SeedMaster);
    turn(&mut game, OWNER, 1, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        "seed-master-paid-place",
    );
    play(
        &mut game,
        OWNER,
        SEED_MASTER,
        json!({"food":1}),
        "seed-master-paid",
    );
    turn(&mut game, OWNER, 1, 1);
    place(
        &mut game,
        OWNER,
        1,
        "grain_seeds",
        "seed-master-personal-grain",
    );
    finish(&mut game);
    turn(&mut game, OWNER, 2, 0);
    let initial = observe(&mut game, OWNER);
    assert_eq!(stock(&initial, OWNER, "grain"), 1);
    assert_eq!(stock(&initial, OWNER, "food"), 1);
    assert_eq!(stock(&initial, OWNER, "vegetable"), 0);
    let forward =
        conversion(&initial, 0).expect("Seed Master must expose the grain plus Food recipe");
    for (id, field, value) in [
        ("seed-master-zero-units", "units", json!(0)),
        ("seed-master-invalid-recipe", "recipe_index", json!(2)),
        ("seed-master-wrong-user", "player", json!(3)),
    ] {
        let mut invalid = forward.clone();
        invalid[field] = value;
        reject(&mut game, id, invalid);
    }
    convert(&mut game, OWNER, forward.clone(), "seed-master-forward");
    let vegetable = observe(&mut game, OWNER);
    assert_eq!(stock(&vegetable, OWNER, "grain"), 0);
    assert_eq!(stock(&vegetable, OWNER, "food"), 0);
    assert_eq!(stock(&vegetable, OWNER, "vegetable"), 1);
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    let reverse =
        conversion(&vegetable, 1).expect("Seed Master must expose the vegetable to grain recipe");
    convert(&mut game, OWNER, reverse, "seed-master-reverse");
    let grain = observe(&mut game, OWNER);
    assert_eq!(stock(&grain, OWNER, "grain"), 1);
    assert_eq!(stock(&grain, OWNER, "food"), 0);
    assert_eq!(stock(&grain, OWNER, "vegetable"), 0);
    reject(
        &mut game,
        "seed-master-grain-cannot-replace-missing-food",
        forward,
    );
    checkpoint(&mut game);
    let record = assert_replay(&mut game);
    assert_eq!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["command"]["type"] == "convert_card"
                && entry["command"]["card"] == SEED_MASTER)
            .count(),
        2
    );
    last_undo(
        &mut game,
        OWNER,
        &before_last,
        &before_record,
        &before_views,
        "seed-master-last-reverse-undo",
    );
}

fn borrowed_seed_master_deal() -> Game {
    let seed = (0..4096)
        .find(|&seed| {
            let setup =
                agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::G, Deck::Cz])
                    .unwrap()
                    .initial_setup_snapshot()
                    .unwrap();
            setup.hands[OWNER].contains(&CardId::SeedMaster)
                && setup.hands[0].contains(&CardId::JackOfAllTrades)
        })
        .expect("bounded natural E+G+Cz deal containing separate Seed Master and Jack owners");
    Game::new_with_decks_and_starting_player(seed, "e,g,cz", OWNER)
}

fn seed_master_borrowing_option(view: &Value) -> Option<Value> {
    view["legal_actions"]
        .as_array()?
        .iter()
        .find(|command| {
            command["type"] == "choose_effect_option"
                && command["option"]["kind"] == "borrow_occupation"
                && command["option"]["owner"] == OWNER
                && command["option"]["card"] == SEED_MASTER
        })
        .cloned()
}

#[test]
fn seed_master_natural_paid_jack_copy_uses_own_inventory_with_live_lease_and_strict_replay_before_last_undo()
 {
    let mut game = borrowed_seed_master_deal();
    turn(&mut game, OWNER, 1, 0);
    place(
        &mut game,
        OWNER,
        0,
        "p5_occupation_or_family_growth",
        "borrowed-seed-master-owner-place",
    );
    play(
        &mut game,
        OWNER,
        SEED_MASTER,
        json!({"food":1}),
        "borrowed-seed-master-owner",
    );
    turn(&mut game, 0, 1, 1);
    place(
        &mut game,
        0,
        1,
        "grain_seeds",
        "borrowed-seed-master-personal-grain",
    );
    finish(&mut game);
    turn(&mut game, 0, 2, 0);
    place(
        &mut game,
        0,
        0,
        "p5_occupation_or_family_growth",
        "borrowed-seed-master-jack-place",
    );
    play(
        &mut game,
        0,
        JACK,
        json!({"food":1}),
        "borrowed-seed-master-jack",
    );
    turn(&mut game, 0, 2, 1);
    let before = observe(&mut game, 0);
    assert_eq!(before["cards"]["owned"][0], json!([JACK]));
    assert!(
        before["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(SEED_MASTER))
    );
    assert_eq!(stock(&before, 0, "grain"), 1);
    assert!(stock(&before, 0, "food") >= 2);
    let physical_inventory = before["players"][OWNER]["inventory"].clone();
    drive_until(
        &mut game,
        "observed Seed Master borrowing option between actions",
        |view| seed_master_borrowing_option(view).is_some(),
    );
    let choice = seed_master_borrowing_option(&game.observation).unwrap();
    apply_cli(
        &mut game,
        0,
        &[
            "choose-effect-option",
            "--player",
            "0",
            "--key",
            &choice["key"].to_string(),
            "--option",
            &choice["option"].to_string(),
            "--id",
            "borrowed-seed-master-copy-choice",
        ],
    );
    drive_until(
        &mut game,
        "actual one Food borrowing payment Body",
        |view| {
            view["lifecycle"]["subject"]["type"] == "ability_payment"
                && view["lifecycle"]["subject"]["goods"] == json!({"food":1})
                && view["lifecycle"]["boundary"].is_null()
        },
    );
    assert_eq!(
        stock(&observe(&mut game, 0), 0, "food"),
        stock(&before, 0, "food")
    );
    checkpoint(&mut game);
    apply_cli(
        &mut game,
        0,
        &["advance", "--id", "borrowed-seed-master-copy-payment"],
    );
    assert_eq!(
        stock(&observe(&mut game, 0), 0, "food"),
        stock(&before, 0, "food") - 1
    );
    drive_until(
        &mut game,
        "borrowed personal-stock conversion choice",
        |view| conversion(view, 0).is_some() && !view["cards"]["occupation_lease"].is_null(),
    );
    let command = conversion(&game.observation, 0).unwrap();
    retry_command(
        &mut game,
        0,
        "borrowed-seed-master-conversion-choice",
        command,
    );
    at_conversion_body(&mut game);
    let pending = checkpoint(&mut game);
    let lease = &pending["state"]["card_table"]["occupation_lease"];
    assert!(
        !lease.is_null(),
        "actual pending conversion lost its live borrowed source"
    );
    assert_eq!(lease["source"]["jack"]["card"], JACK);
    assert_eq!(lease["source"]["jack"]["owner"], 0);
    assert_eq!(lease["source"]["copied"]["card"], SEED_MASTER);
    assert_eq!(lease["source"]["copied"]["owner"], OWNER);
    apply_cli(
        &mut game,
        0,
        &["advance", "--id", "borrowed-seed-master-conversion-body"],
    );
    let converted = observe(&mut game, 0);
    assert_eq!(stock(&converted, 0, "food"), stock(&before, 0, "food") - 2);
    assert_eq!(stock(&converted, 0, "grain"), 0);
    assert_eq!(
        stock(&converted, 0, "vegetable"),
        stock(&before, 0, "vegetable") + 1
    );
    equal(
        &converted["players"][OWNER]["inventory"],
        &physical_inventory,
        "borrowed conversion consumed or rewarded the physical owner's inventory",
    );
    finish(&mut game);
    let after_conversion = observe(&mut game, 0);
    assert_eq!(after_conversion["current_player"], 0);
    assert!(
        !after_conversion["cards"]["occupation_lease"].is_null(),
        "personal-stock conversion consumed the next-work-turn lease"
    );
    let before_last = checkpoint(&mut game);
    let before_record = game.cli_for(0, &["record"]);
    let before_views: Vec<_> = (0..5)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    place(
        &mut game,
        0,
        1,
        "forest",
        "borrowed-seed-master-real-work-turn",
    );
    finish(&mut game);
    assert!(
        observe(&mut game, 0)["cards"]["occupation_lease"].is_null(),
        "actual work-turn handoff retained the copied occupation"
    );
    checkpoint(&mut game);
    assert_replay(&mut game);
    last_undo(
        &mut game,
        0,
        &before_last,
        &before_record,
        &before_views,
        "borrowed-seed-master-last-work-turn-undo",
    );
}
