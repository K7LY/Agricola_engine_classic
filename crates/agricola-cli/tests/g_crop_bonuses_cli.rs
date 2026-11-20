#[allow(dead_code)]
mod support;

use agricola_core::cards::{CardId, Deck};
use serde_json::{Value, json};
use std::fs;
use support::Game;

const OWNER: usize = 0;
const DUNGHILL: &str = "108072";
const HORSE_BARN: &str = "108084";
const SEASONAL: &str = "108104";
const FILLER: &[&str] = &[
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "p5_wood_4",
    "p5_reed_stone_wood",
    "grain_seeds",
    "p5_clay_3",
    "p5_build_room_or_traveling_players",
    "fishing",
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
        game.request(json!({"id":"g-crop-bonuses-observe","method":"observe","player":viewer}));
    assert_eq!(reply["ok"], true);
    reply["result"].clone()
}
fn equal(left: &Value, right: &Value, context: &str) {
    assert!(left == right, "{context}");
}
fn next_command(view: &Value) -> Option<Value> {
    let actions = view["legal_actions"].as_array()?;
    ["advance","finish_timing","finish_action","finish_bake","choose_traveling_players"].iter()
        .find_map(|kind|actions.iter().find(|action|action["type"]==*kind)).cloned()
        .or_else(|| {
            let choices = view["timing"]["choices"].as_array()?;
            let choice = choices.iter().find(|choice| choice["execution"] == "mandatory")?;
            actions.iter().find(|action| action["type"] == "choose_effect" && action["key"] == choice["key"]).cloned()
        })
        .or_else(||actions.iter().find(|action|action["type"]=="choose_family_growth_destination" && action["destination"]=="supply").cloned())
        .or_else(|| actions.iter().filter(|action| action["type"] == "feed")
            .max_by_key(|action| action["food"].as_u64().unwrap()).cloned())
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
    for _ in 0..3000 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        assert!(
            game.observation["round"].as_u64().unwrap() <= 5,
            "G crop bonus route passed round5 before {goal}"
        );
        let command=next_command(&game.observation).unwrap_or_else(||panic!("G crop bonus route blocked before {goal}: {}",json!({"round":game.observation["round"],"phase":game.observation["phase"],"current":game.observation["current_player"],"stage":game.observation["pending"]["next_stage"],"subject":game.observation["lifecycle"]["subject"]["type"],"decision":game.observation["decision_player"],"timing_player":game.observation["timing"]["player"],"legal_types":game.observation["legal_actions"].as_array().map(|actions| actions.iter().map(|action|action["type"].clone()).collect::<Vec<_>>())})));
        game.apply(command);
    }
    panic!("G crop bonus route exceeded its command bound before {goal}");
}
fn at_stage(game: &mut Game, stage: &str) {
    game.observe_decision();
    let action = game.observation["pending"]["action_event_id"]
        .as_u64()
        .expect("a local stage wait requires a real pending action");
    for _ in 0..128 {
        game.observe_decision();
        let view = &game.observation;
        assert_eq!(
            view["pending"]["action_event_id"].as_u64(),
            Some(action),
            "left action {action} before {stage}: {}",
            json!({
                "round":view["round"],"phase":view["phase"],"space":view["pending"]["space"],
                "stage":view["pending"]["next_stage"],"subject":view["lifecycle"]["subject"]["type"]
            })
        );
        if view["pending"]["next_stage"] == stage && view["lifecycle"].is_null() {
            return;
        }
        let command = next_command(view).unwrap_or_else(|| {
            panic!(
                "local action {action} cannot reach {stage}: {}",
                json!({
                    "space":view["pending"]["space"],"stage":view["pending"]["next_stage"],
                    "subject":view["lifecycle"]["subject"]["type"]
                })
            )
        });
        game.apply(command);
    }
    panic!("local action {action} exceeded its stage bound before {stage}");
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
fn apply_cli(game: &mut Game, player: usize, args: &[&str]) {
    game.cli_apply_for(player, args);
}

fn reject(game: &mut Game, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let before: Vec<_> = (0..2).map(|viewer| observe(game, viewer)).collect();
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

fn recovered_snapshot(game: &Game) -> Value {
    serde_json::to_value(recovered_core(game)).unwrap()
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn assert_public_record_and_replay(game: &mut Game) -> Value {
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
    for viewer in [OWNER, 1] {
        let live = without_undo_ui(observe(game, viewer));
        let replay = game.cli_for(viewer, &["replay"]);
        equal(
            &without_undo_ui(replay["observation"].clone()),
            &live,
            "CLI replay changed the viewer's observation",
        );
        equal(
            &replay["record"],
            &record,
            "CLI replay changed the public record",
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

fn choose_card(game: &mut Game, card: &str, id: &str) {
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["type"] == "choose_card" && command["card"] == card),
        "the real decision must offer the selected card"
    );
    apply_cli(
        game,
        OWNER,
        &["choose-card", "--player", "0", "--card", card, "--id", id],
    );
}

fn commit_card(game: &mut Game, card: &str, payment: Value, label: &str) {
    at_stage(game, "action_choice");
    choose_card(game, card, &format!("{label}-choice"));
    if !payment.as_object().unwrap().is_empty() {
        at_stage(game, "card_payment_body");
        let actual = &game.observation["pending"]["card"]["payment"];
        assert!(
            actual == &payment,
            "ordinary card price changed for {card} ({label}): expected={payment}, actual={actual}"
        );
        apply_cli(
            game,
            OWNER,
            &["advance", "--id", &format!("{label}-payment")],
        );
    }
    at_stage(game, "card_body");
    let actual = &game.observation["pending"]["card"]["payment"];
    assert!(
        actual == &payment,
        "committed card price changed for {card} ({label}): expected={payment}, actual={actual}"
    );
    apply_cli(game, OWNER, &["advance", "--id", &format!("{label}-body")]);
}

fn last_undo(game: &mut Game, before: &Value, record: &Value, views: &[Value], id: &str) {
    apply_cli(game, OWNER, &["undo", "--player", "0", "--id", id]);
    let undone = recovered_snapshot(game);
    equal(
        &undone["state"],
        &before["state"],
        "last Undo changed the full preceding State",
    );
    equal(
        &game.cli_for(OWNER, &["record"]),
        record,
        "last Undo changed the complete preceding record",
    );
    for (viewer, expected) in views.iter().enumerate() {
        equal(
            &without_undo_ui(observe(game, viewer)),
            expected,
            "last Undo changed a complete view",
        );
    }
}

fn prerequisite_occupation(card: CardId) -> bool {
    agricola_core::cards::card(card).is_ok_and(|definition| {
        definition.kind == agricola_core::cards::CardKind::Occupation
            && definition.cost == agricola_core::cards::CardCost::OccupationActionFee
            && definition.additional_play_cost.is_empty()
            && definition.self_before_payment_receipt.is_empty()
            && definition.prerequisite == agricola_core::cards::Prerequisite::None
            && definition.abilities.is_empty()
            && definition
                .modifiers
                .iter()
                .all(|modifier| matches!(modifier, agricola_core::cards::Modifier::EndScore { .. }))
            && agricola_core::cards::on_play(card, 1).is_ok_and(|effects| effects.is_empty())
    })
}

fn normal_deal(required: &[&str], count: usize) -> (Game, Vec<String>) {
    let required: Vec<CardId> = required.iter().map(|id| id.parse().unwrap()).collect();
    let (seed, occupations) = (0..262144)
        .find_map(|seed| {
            let setup = agricola_core::Game::with_decks(seed, OWNER, vec![Deck::E, Deck::G])
                .unwrap()
                .initial_setup_snapshot()
                .unwrap();
            if !required
                .iter()
                .all(|card| setup.hands[OWNER].contains(card))
            {
                return None;
            }
            let occupations: Vec<_> = setup.hands[OWNER]
                .iter()
                .copied()
                .filter(|card| prerequisite_occupation(*card))
                .take(count)
                .map(|card| {
                    serde_json::to_value(card)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
                .collect();
            (occupations.len() == count).then_some((seed, occupations))
        })
        .expect("bounded natural E/G deal with the minors and ordinary paid prerequisites");
    (
        Game::new_with_decks_and_starting_player(seed, "e,g", OWNER),
        occupations,
    )
}

fn paid_occupation(game: &mut Game, card: &str, round: u8, label: &str) {
    turn(game, OWNER, round, 0);
    let before = observe(game, OWNER);
    place(game, OWNER, 0, "p5_occupation_or_family_growth", label);
    commit_card(game, card, json!({"food":1}), &format!("{label}-card"));
    finish(game);
    let after = observe(game, OWNER);
    assert_eq!(
        stock(&after, OWNER, "food"),
        stock(&before, OWNER, "food") - 1
    );
    assert!(
        after["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(card))
    );
}

fn minor(game: &mut Game, card: &str, round: u8, worker: usize, payment: Value, label: &str) {
    turn(game, OWNER, round, worker);
    let before = observe(game, OWNER);
    place(game, OWNER, worker, "starting_player", label);
    commit_card(game, card, payment.clone(), &format!("{label}-card"));
    finish(game);
    let after = observe(game, OWNER);
    assert!(
        after["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .contains(&json!(card))
    );
    for (good, amount) in payment.as_object().unwrap() {
        assert_eq!(
            stock(&after, OWNER, good),
            stock(&before, OWNER, good) - amount.as_u64().unwrap()
        );
    }
}

fn grain(game: &mut Game, round: u8, worker: usize, label: &str) {
    turn(game, OWNER, round, worker);
    let before = observe(game, OWNER);
    place(game, OWNER, worker, "grain_seeds", label);
    finish(game);
    assert_eq!(
        stock(&observe(game, OWNER), OWNER, "grain"),
        stock(&before, OWNER, "grain") + 1
    );
}

fn plow(game: &mut Game, round: u8, worker: usize, adjacent: Option<u64>, label: &str) -> u64 {
    turn(game, OWNER, round, worker);
    place(game, OWNER, worker, "plow_field", label);
    at_stage(game, "action_choice");
    let command = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_farm"
                && command["plan"]["type"] == "plow"
                && command["plan"]["cells"].as_array().is_some_and(|cells| {
                    cells.len() == 1
                        && adjacent.is_none_or(|stable| {
                            let cell = cells[0].as_u64().unwrap();
                            (cell % 5).abs_diff(stable % 5) + (cell / 5).abs_diff(stable / 5) == 1
                        })
                })
        })
        .expect("the real Plow action offers the intended empty physical field")
        .clone();
    let cell = command["plan"]["cells"][0].as_u64().unwrap();
    game.apply_id(&format!("{label}-choice"), command);
    at_stage(game, "farm_body");
    apply_cli(game, OWNER, &["advance", "--id", &format!("{label}-body")]);
    finish(game);
    let after = observe(game, OWNER);
    assert_eq!(
        after["players"][OWNER]["farm"]["cells"][cell as usize]["kind"],
        "field"
    );
    cell
}

fn crop_count(view: &Value, cell: u64) -> u64 {
    let field = &view["players"][OWNER]["farm"]["cells"][cell as usize];
    assert_eq!(field["kind"], "field");
    let stacks = field["stacks"].as_array().unwrap();
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0]["crop"], "grain");
    stacks[0]["count"].as_u64().unwrap()
}

fn sow(game: &mut Game, cells: &[u64], label: &str) -> Value {
    place(game, OWNER, 0, "sow_and_bake", label);
    at_stage(game, "action_choice");
    let plantings: Vec<_> = cells
        .iter()
        .map(|cell| {
            json!({
                "site":{"kind":"farm_cell","cell":cell},"crop":"grain"
            })
        })
        .collect();
    let plan = json!({"type":"sow","plantings":plantings});
    let command = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["type"] == "choose_farm" && command["plan"] == plan)
        .expect("the ordinary Sow action offers the full physical planting plan")
        .clone();
    let mut duplicate = command.clone();
    duplicate["plan"]["plantings"]
        .as_array_mut()
        .unwrap()
        .push(plantings[0].clone());
    reject(
        game,
        &format!("{label}-duplicate-field-rejected"),
        duplicate,
    );
    let before = observe(game, OWNER);
    game.apply_id(&format!("{label}-choice"), command);
    at_stage(game, "farm_body");
    assert_eq!(
        stock(&game.observation, OWNER, "grain"),
        stock(&before, OWNER, "grain")
    );
    apply_cli(game, OWNER, &["advance", "--id", &format!("{label}-body")]);
    let after = observe(game, OWNER);
    assert_eq!(
        stock(&after, OWNER, "grain"),
        stock(&before, OWNER, "grain") - cells.len() as u64
    );
    let bodies: Vec<_> = after["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == OWNER
                && event["stage"] == "farm_body"
                && event["farm"]["plan"] == plan
        })
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["operation"]["target"], "crop-sow");
    assert_eq!(bodies[0]["farm"]["cost"], json!({"grain":cells.len()}));
    assert!(!after["trace"].as_array().unwrap().iter().any(|event| {
        event["operation"]["target"] == "goods-pay"
            && event["operation"]["parent_event_id"] == bodies[0]["operation"]["event_id"]
    }));
    bodies[0]["operation"].clone()
}

fn activation(snapshot: &Value, card: &str) -> Value {
    snapshot["state"]["card_table"]["activations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["card"] == card)
        .unwrap()["activation"]["event_id"]
        .clone()
}

#[test]
fn g_seasonal_plants_natural_last_seeds_mandatory_choice_record_and_undo() {
    let (mut game, occupations) = normal_deal(&[SEASONAL], 1);
    paid_occupation(&mut game, &occupations[0], 1, "seasonal-paid-prerequisite");
    minor(&mut game, SEASONAL, 1, 1, json!({}), "seasonal-real-minor");
    let active = recovered_snapshot(&game);
    let source = json!({"kind":"physical","source":{
        "card":SEASONAL,"owner":OWNER,"activation_event_id":activation(&active, SEASONAL)
    }});
    grain(&mut game, 2, 0, "seasonal-first-seed");
    let first = plow(&mut game, 2, 1, None, "seasonal-first-plow");
    let second = plow(&mut game, 3, 0, None, "seasonal-second-plow");
    assert_ne!(first, second);
    grain(&mut game, 3, 1, "seasonal-last-seed");
    turn(&mut game, OWNER, 4, 0);
    assert_eq!(stock(&game.observation, OWNER, "grain"), 2);
    let before_last = recovered_snapshot(&game);
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..2)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    let sow_operation = sow(&mut game, &[first, second], "seasonal-real-even-sow");
    drive_until(
        &mut game,
        "Seasonal Plants' actual mandatory target choice",
        |view| {
            view["timing"]["choices"].as_array().is_some_and(|choices| {
                choices
                    .iter()
                    .any(|choice| choice["source_card"] == SEASONAL)
            })
        },
    );
    let offered = observe(&mut game, OWNER);
    let other = observe(&mut game, 1);
    assert_eq!(other["decision_player"], OWNER);
    assert_eq!(other["legal_actions"], json!([]));
    assert_eq!(stock(&offered, OWNER, "grain"), 0);
    assert_eq!(crop_count(&offered, first), 3);
    assert_eq!(crop_count(&offered, second), 3);
    let choice = offered["timing"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["source_card"] == SEASONAL)
        .unwrap();
    assert_eq!(choice["execution"], "mandatory");
    let candidates: Vec<_> = offered["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|command| {
            command["type"] == "choose_effect_option"
                && command["key"] == choice["key"]
                && command["option"]["kind"] == "place_crops"
        })
        .collect();
    assert_eq!(candidates.len(), 2);
    assert!(
        candidates
            .iter()
            .all(|command| command["option"]["stacks"].as_array().unwrap().len() == 1)
    );
    let command = Value::clone(
        candidates
            .iter()
            .find(|command| command["option"]["stacks"][0]["cell"] == first)
            .expect("both actual new physical stacks remain eligible after paying the last seeds"),
    );
    reject(
        &mut game,
        "seasonal-mandatory-finish-rejected",
        json!({"type":"finish_timing","player":OWNER}),
    );
    let mut duplicate = command.clone();
    duplicate["option"]["stacks"] = json!([
        command["option"]["stacks"][0],
        command["option"]["stacks"][0]
    ]);
    reject(&mut game, "seasonal-duplicate-stack-rejected", duplicate);
    let mut two = command.clone();
    two["option"]["stacks"] = json!([
        candidates[0]["option"]["stacks"][0],
        candidates[1]["option"]["stacks"][0]
    ]);
    reject(&mut game, "seasonal-only-one-new-stack-rejected", two);
    game.apply_id("seasonal-selected-new-stack", command.clone());
    drive_until(&mut game, "the selected crop placement Body", |view| {
        view["lifecycle"]["subject"]["type"] == "crop_placement"
            && view["lifecycle"]["boundary"].is_null()
    });
    let queued = observe(&mut game, OWNER);
    assert_eq!(queued["lifecycle"]["operation"]["target"], "crop-place");
    assert_eq!(
        queued["lifecycle"]["operation"]["parent_event_id"],
        sow_operation["event_id"]
    );
    equal(
        &queued["lifecycle"]["subject"]["source"]["source"],
        &source,
        "crop placement lost the actual Seasonal source",
    );
    assert_eq!(
        queued["lifecycle"]["subject"]["stacks"],
        command["option"]["stacks"]
    );
    assert_eq!(queued["lifecycle"]["subject"]["amount"], 1);
    assert_eq!(crop_count(&queued, first), 3);
    let other_queued = observe(&mut game, 1);
    game.restart();
    equal(
        &observe(&mut game, OWNER),
        &queued,
        "restart changed the owner's pending crop placement",
    );
    equal(
        &observe(&mut game, 1),
        &other_queued,
        "restart changed the other player's pending view",
    );
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "seasonal-crop-placement-body"],
    );
    finish(&mut game);
    let completed = observe(&mut game, OWNER);
    assert_eq!(crop_count(&completed, first), 4);
    assert_eq!(crop_count(&completed, second), 3);
    assert_eq!(stock(&completed, OWNER, "grain"), 0);
    let placements: Vec<_> = completed["lifecycle_trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == OWNER
                && event["boundary"].is_null()
                && event["result"]["type"] == "crop_placement"
        })
        .collect();
    assert_eq!(placements.len(), 1);
    equal(
        &placements[0]["result"]["source"]["source"],
        &source,
        "the placement result changed its physical source",
    );
    assert_eq!(
        placements[0]["result"]["stacks"],
        command["option"]["stacks"]
    );
    let record = assert_public_record_and_replay(&mut game);
    let choices: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| &entry["command"])
        .filter(|command| command["type"] == "choose_crop_bonus")
        .collect();
    assert_eq!(choices.len(), 1);
    assert_eq!(
        choices[0]["crops"],
        json!([{"site":{"kind":"farm_cell","cell":first},"crop_ordinal":0}])
    );
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "seasonal-last-real-sow-undo",
    );
}

#[test]
fn g_horse_barn_dunghill_natural_paid_prerequisites_adjacent_sow_and_undo() {
    let (mut game, occupations) = normal_deal(&[HORSE_BARN, DUNGHILL], 2);
    paid_occupation(&mut game, &occupations[0], 1, "horse-first-paid-occupation");
    turn(&mut game, OWNER, 1, 1);
    place(&mut game, OWNER, 1, "p5_wood_4", "horse-real-four-wood");
    finish(&mut game);
    assert_eq!(stock(&observe(&mut game, OWNER), OWNER, "wood"), 4);
    paid_occupation(
        &mut game,
        &occupations[1],
        2,
        "dunghill-second-paid-occupation",
    );
    minor(&mut game, HORSE_BARN, 2, 1, json!({}), "horse-real-minor");
    minor(
        &mut game,
        DUNGHILL,
        3,
        0,
        json!({"wood":1}),
        "dunghill-real-paid-minor",
    );
    assert_eq!(
        agricola_core::cards::card(DUNGHILL.parse().unwrap())
            .unwrap()
            .printed_points,
        0
    );
    let played = observe(&mut game, OWNER);
    assert_eq!(stock(&played, OWNER, "wood"), 3);
    assert_eq!(
        played["cards"]["owned"][OWNER]
            .as_array()
            .unwrap()
            .iter()
            .filter(|id| {
                agricola_core::cards::metadata(id.as_str().unwrap().parse().unwrap()).kind
                    == agricola_core::cards::CardKind::Occupation
            })
            .count(),
        2
    );
    let active = recovered_snapshot(&game);
    let horse_activation = activation(&active, HORSE_BARN);
    let dunghill_activation = activation(&active, DUNGHILL);
    turn(&mut game, OWNER, 3, 1);
    place(
        &mut game,
        OWNER,
        1,
        "build_rooms_or_stables",
        "horse-real-stable-opportunity",
    );
    at_stage(&mut game, "action_choice");
    let command = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| {
            command["type"] == "choose_farm"
                && command["plan"]["type"] == "build"
                && command["plan"]["rooms"]
                    .as_array()
                    .is_some_and(Vec::is_empty)
                && command["plan"]["stables"]
                    .as_array()
                    .is_some_and(|stables| stables.len() == 1)
        })
        .expect("the normal build action offers a single normally paid stable")
        .clone();
    let stable_cell = command["plan"]["stables"][0].as_u64().unwrap();
    let stable_plan = command["plan"].clone();
    game.apply_id("horse-stable-choice", command);
    at_stage(&mut game, "payment_body");
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "horse-stable-normal-wood-payment"],
    );
    let paid = observe(&mut game, OWNER);
    assert_eq!(stock(&paid, OWNER, "wood"), 1);
    assert!(
        paid["players"][OWNER]["farm"]["stables"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    at_stage(&mut game, "farm_body");
    apply_cli(
        &mut game,
        OWNER,
        &["advance", "--id", "horse-stable-real-body"],
    );
    finish(&mut game);
    let built = observe(&mut game, OWNER);
    assert_eq!(
        built["players"][OWNER]["farm"]["stables"],
        json!([stable_cell])
    );
    let stable_bodies: Vec<_> = built["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["actor"] == OWNER
                && event["stage"] == "farm_body"
                && event["farm"]["plan"] == stable_plan
        })
        .collect();
    assert_eq!(stable_bodies.len(), 1);
    assert_eq!(stable_bodies[0]["farm"]["cost"], json!({"wood":2}));
    grain(&mut game, 4, 0, "horse-real-seed");
    let field = plow(
        &mut game,
        4,
        1,
        Some(stable_cell),
        "horse-real-adjacent-plow",
    );
    turn(&mut game, OWNER, 5, 0);
    let before = observe(&mut game, OWNER);
    assert_eq!(stock(&before, OWNER, "grain"), 1);
    for animal in ["sheep", "boar", "cattle"] {
        assert_eq!(stock(&before, OWNER, animal), 0);
    }
    assert!(
        before["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| event["result"]["type"] != "crop_placement")
    );
    let before_last = recovered_snapshot(&game);
    equal(
        &activation(&before_last, HORSE_BARN),
        &horse_activation,
        "Horse Barn's real activation changed",
    );
    equal(
        &activation(&before_last, DUNGHILL),
        &dunghill_activation,
        "Dunghill's real activation changed",
    );
    let before_record = game.cli_for(OWNER, &["record"]);
    let before_views: Vec<_> = (0..2)
        .map(|viewer| without_undo_ui(observe(&mut game, viewer)))
        .collect();
    sow(&mut game, &[field], "horse-actual-adjacent-sow");
    finish(&mut game);
    let completed = observe(&mut game, OWNER);
    assert_eq!(crop_count(&completed, field), 4);
    assert_eq!(stock(&completed, OWNER, "grain"), 0);
    assert_eq!(stock(&completed, OWNER, "wood"), 1);
    assert!(
        completed["lifecycle_trace"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| event["result"]["type"] != "crop_placement")
    );
    let saved = fs::read(&game.save).unwrap();
    let record = game.cli_for(OWNER, &["record"]);
    let replay = game.cli_for(OWNER, &["replay"]);
    assert_eq!(crop_count(&replay["observation"], field), 4);
    assert_eq!(replay["record"], record);
    assert_eq!(fs::read(&game.save).unwrap(), saved);
    last_undo(
        &mut game,
        &before_last,
        &before_record,
        &before_views,
        "horse-last-real-sow-undo",
    );
}
