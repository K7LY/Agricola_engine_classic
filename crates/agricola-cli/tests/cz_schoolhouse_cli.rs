#[allow(dead_code)]
mod support;

use agricola_core::cards::{self, CardId, CardKind, Deck, Prerequisite};
use serde_json::{Value, json};
use std::fs;
use support::Game;

const SCHOOL: &str = "107014";
const TEACHER: &str = "107004";
const FILLER: &[&str] = &[
    "day_laborer",
    "forest",
    "clay_pit",
    "reed_bank",
    "fishing",
    "p5_wood_4",
    "p5_clay_3",
    "grain_seeds",
    "p5_reed_stone_wood",
    "p5_build_room_or_traveling_players",
];

fn normal_deal() -> (Game, String, Vec<String>) {
    let (seed, occupation, foreign_hand) = (0..4096)
        .find_map(|seed| {
            let core = agricola_core::Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
            let setup = core.initial_setup_snapshot().unwrap();
            (setup.hands[0].contains(&CardId::Schoolhouse)
                && setup.hands[1].contains(&CardId::TeacherOfNations)
                && setup.round_order[..2]
                    .iter()
                    .any(|space| space == "major_or_minor"))
            .then_some(())?;
            let occupation = setup.hands[0].iter().find_map(|&id| {
                let card = cards::card(id).ok()?;
                (card.kind == CardKind::Occupation
                    && card.additional_play_cost.is_empty()
                    && card.self_before_payment_receipt.is_empty()
                    && card.abilities.is_empty()
                    && card.modifiers.is_empty()
                    && card.prerequisite == Prerequisite::None
                    && cards::on_play(id, 2).is_ok_and(|effects| effects.is_empty()))
                .then(|| id.to_string())
            })?;
            Some((
                seed,
                occupation,
                setup.hands[1].iter().map(ToString::to_string).collect(),
            ))
        })
        .expect("a normal E/Cz deal has Schoolhouse, an ordinary occupation and a foreign Teacher");
    let game = Game::new_with_decks(seed, "e,cz");
    assert_eq!(game.observation["decks"], json!(["cz", "e"]));
    assert!(
        game.observation["cards"]["hand"]
            .as_array()
            .unwrap()
            .contains(&json!(SCHOOL))
    );
    (game, occupation, foreign_hand)
}

fn settled(view: &Value) -> bool {
    view["pending"].is_null() && view["lifecycle"].is_null() && view["timing"].is_null()
}

fn drive_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
    for _ in 0..900 {
        game.observe_decision();
        if stop(&game.observation) {
            return;
        }
        let actions = game.observation["legal_actions"].as_array().unwrap();
        let command = game.observation["timing"]["choices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|choice| choice["execution"] == "mandatory")
            .find_map(|choice| {
                actions.iter().find(|action| {
                    action["type"] == "choose_effect"
                        && action["player"] == game.observation["timing"]["player"]
                        && action["key"] == choice["key"]
                })
            })
        .or_else(|| {
            [
                "advance",
                "finish_timing",
                "finish_action",
                "choose_traveling_players",
            ]
            .iter()
            .find_map(|kind| actions.iter().find(|action| action["type"] == *kind))
        })
        .or_else(|| {
            actions.iter().find(|action| {
                action["type"] == "place" && FILLER.contains(&action["space"].as_str().unwrap())
            })
        })
        .unwrap_or_else(|| {
            let legal_types: Vec<_> = actions.iter().map(|action| &action["type"]).collect();
            panic!(
                "Schoolhouse route stopped: round={}, phase={}, player={}, stage={}, target={}, legal_types={legal_types:?}",
                game.observation["round"],
                game.observation["phase"],
                game.observation["decision_player"],
                game.observation["pending"]["next_stage"],
                game.observation["lifecycle"]["operation"]["target"]
            )
        })
        .clone();
        apply_step(game, command);
    }
    panic!("Schoolhouse route exceeded its three-round continuation bound");
}

fn apply_step(game: &mut Game, command: Value) {
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let next = saved["recovery_commands"].as_array().unwrap().len();
    // A saved branch retains accepted IDs while its transport counter starts over.
    game.apply_id(&format!("school-step-{next}"), command);
}

fn place(game: &mut Game, space: &str) {
    game.observe_decision();
    let command = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["type"] == "place" && action["space"] == space)
        .expect("requested Schoolhouse route placement is legal")
        .clone();
    apply_step(game, command);
    for _ in 0..80 {
        game.observe_decision();
        if settled(&game.observation)
            || !game.observation["legal_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|action| action["type"] == "advance")
        {
            return;
        }
        apply_step(game, json!({"type":"advance"}));
    }
    panic!("Schoolhouse placement did not settle within its continuation bound");
}

fn saved_branch(saved: &[u8], observation: &Value) -> Game {
    let snapshot: Value = serde_json::from_slice(saved).unwrap();
    assert_eq!(observation["viewer"], 0);
    let mut branch = Game::new_with_decks(snapshot["seed"].as_u64().unwrap(), "e,cz");
    fs::write(&branch.save, saved).unwrap();
    branch.observation = observation.clone();
    branch.restart();
    assert!(fs::read(&branch.save).unwrap() == saved);
    branch
}

fn turn(game: &mut Game, round: u8, player: usize, used: usize) {
    drive_until(game, |view| {
        view["round"] == round
            && view["phase"] == "work"
            && view["current_player"] == player
            && settled(view)
            && view["players"][player]["workers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|worker| !worker.is_null())
                .count()
                == used
    });
}

fn stock(view: &Value, player: usize, good: &str) -> u64 {
    view["players"][player]["inventory"][good]
        .as_u64()
        .unwrap_or(0)
}

fn owned(view: &Value, player: usize, card: &str) -> bool {
    view["cards"]["owned"][player]
        .as_array()
        .unwrap()
        .contains(&json!(card))
}

fn body<'a>(view: &'a Value, player: usize, card: &str) -> &'a Value {
    let events: Vec<_> = view["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| {
            event["stage"] == "card_body"
                && event["actor"] == player
                && event["card"]["card"] == card
        })
        .collect();
    assert_eq!(events.len(), 1, "{card} must have one successful Body");
    events[0]
}

fn retry(game: &mut Game, player: usize, args: &[&str]) {
    game.cli_apply_for(player, args);
    let accepted = fs::read(&game.save).unwrap();
    game.restart();
    game.cli_apply_for(player, args);
    assert!(
        fs::read(&game.save).unwrap() == accepted,
        "retry changed the save"
    );
    game.restart();
}

fn choose(game: &mut Game, player: usize, card: &str, cost: Value, id: &str) {
    retry(
        game,
        player,
        &[
            "choose-card",
            "--player",
            &player.to_string(),
            "--card",
            card,
            "--cost",
            &cost.to_string(),
            "--id",
            id,
        ],
    );
}

fn reject(game: &mut Game, viewer: usize, id: &str, command: Value) {
    let saved = fs::read(&game.save).unwrap();
    let response =
        game.request(json!({"id":id, "method":"apply", "viewer":viewer, "command":command}));
    assert_eq!(response["ok"], false, "{id} was unexpectedly accepted");
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "{id} changed the save"
    );
    game.restart();
}

fn without_undo_ui(mut view: Value) -> Value {
    view.as_object_mut().unwrap().remove("undo_available_for");
    view.as_object_mut().unwrap().remove("undo_barrier_warning");
    view
}

fn observe(game: &mut Game, player: usize) -> Value {
    let response = game.request(json!({"id":"school-observe","method":"observe","player":player}));
    assert_eq!(response["ok"], true);
    response["result"].clone()
}

fn recovered_core(game: &Game) -> agricola_core::Game {
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    let mut core = agricola_core::Game::with_decks(
        saved["seed"].as_u64().unwrap(),
        saved["starting_player"].as_u64().unwrap() as usize,
        serde_json::from_value(saved["decks"].clone()).unwrap(),
    )
    .unwrap();
    for entry in saved["recovery_commands"].as_array().unwrap() {
        assert_eq!(entry["source"], "human");
        core.apply(
            entry["id"].as_str().unwrap(),
            serde_json::from_value(entry["command"].clone()).unwrap(),
        )
        .expect("accepted Schoolhouse command reconstructs");
    }
    core.validate()
        .expect("reconstructed Schoolhouse state validates");
    core
}

fn public_replay_core(record: &agricola_core::GameRecord) -> agricola_core::Game {
    let mut core =
        agricola_core::Game::with_decks(record.seed, record.starting_player, record.decks.clone())
            .unwrap();
    let mut next_id = 0;
    for entry in record
        .commands
        .iter()
        .map(Some)
        .chain(std::iter::once(None))
    {
        while core.automatic_advance_available() {
            core.apply_bot(
                &format!("school-public-replay-{next_id}"),
                agricola_core::Command::Advance,
            )
            .expect("public replay automatic stage succeeds");
            next_id += 1;
        }
        if let Some(entry) = entry {
            let command = entry
                .command
                .resolve(&core)
                .expect("public replay decision resolves");
            core.apply_bot(&format!("school-public-replay-{next_id}"), command)
                .expect("public replay decision succeeds");
            next_id += 1;
        }
    }
    core.validate()
        .expect("reconstructed public replay validates");
    core
}

fn replay(game: &mut Game) {
    assert!(settled(&game.observation));
    let saved = fs::read(&game.save).unwrap();
    let core = recovered_core(game);
    let record = game.cli(&["record"]);
    let path = game.save.with_file_name("school-public-record.json");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let typed: agricola_core::GameRecord = serde_json::from_value(record.clone()).unwrap();
    let replayed = typed.replay().expect("Schoolhouse public decisions replay");
    replayed
        .validate()
        .expect("Schoolhouse public replay validates");
    assert!(
        serde_json::to_value(public_replay_core(&typed)).unwrap()["state"]
            == serde_json::to_value(&core).unwrap()["state"],
        "Schoolhouse public replay changed raw State"
    );
    assert!(
        serde_json::to_value(replayed.record()).unwrap() == record,
        "Schoolhouse public replay changed the complete record"
    );
    for player in 0..5 {
        let live = without_undo_ui(observe(game, player));
        let replay = game.cli_for(player, &["replay"]);
        assert!(
            without_undo_ui(replay["observation"].clone()) == live,
            "Schoolhouse CLI replay changed viewer {player}"
        );
        assert!(
            replay["record"] == record,
            "Schoolhouse CLI replay changed the complete record"
        );
        assert!(
            without_undo_ui(serde_json::to_value(replayed.observe(player).unwrap()).unwrap())
                == live,
            "Schoolhouse Core replay changed viewer {player}"
        );
        assert!(
            game.cli_for(player, &["replay", "--record", path.to_str().unwrap()]) == replay,
            "Schoolhouse external record changed replay"
        );
    }
    assert!(
        fs::read(&game.save).unwrap() == saved,
        "Schoolhouse read-only replay changed the save"
    );
}

fn undo(game: &mut Game, player: usize, state: &Value, views: &[Value], record: &Value, id: &str) {
    retry(
        game,
        player,
        &["undo", "--player", &player.to_string(), "--id", id],
    );
    assert!(
        serde_json::to_value(recovered_core(game)).unwrap()["state"] == *state,
        "Schoolhouse Undo changed raw State"
    );
    for (player, before) in views.iter().enumerate() {
        assert!(
            without_undo_ui(observe(game, player)) == without_undo_ui(before.clone()),
            "Schoolhouse Undo changed viewer {player}"
        );
    }
    assert!(
        game.cli(&["record"]) == *record,
        "Schoolhouse Undo changed the complete record"
    );
}

fn replacement(game: &mut Game, id: &str, occupation: &str, foreign_hand: &[String]) -> Value {
    place(game, "major_or_minor");
    let ordinary: Vec<_> = game.observation["legal_actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["type"] == "choose_card")
        .collect();
    assert!(
        ordinary.iter().any(|action| {
            let card: CardId = serde_json::from_value(action["card"].clone()).unwrap();
            cards::metadata(card).kind == CardKind::MajorImprovement
        }),
        "the original major-or-minor permission remains usable"
    );
    assert!(ordinary.iter().all(|action| {
        let card: CardId = serde_json::from_value(action["card"].clone()).unwrap();
        cards::metadata(card).kind != CardKind::Occupation
    }));
    assert!(
        !game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "finish_action")
    );
    reject(
        game,
        0,
        "school-mandatory-improvement-before-replacement",
        json!({"type":"finish_action","player":0}),
    );
    reject(
        game,
        1,
        "school-wrong-actor",
        json!({"type":"use_schoolhouse","player":1}),
    );
    retry(game, 0, &["use-schoolhouse", "--player", "0", "--id", id]);
    let actions = game.observation["legal_actions"].as_array().unwrap();
    assert!(
        !actions
            .iter()
            .any(|action| action["type"] == "finish_action")
    );
    let choices: Vec<_> = actions
        .iter()
        .filter(|action| action["type"] == "choose_card")
        .collect();
    assert!(!choices.is_empty());
    assert!(choices.iter().all(|action| {
        let card: CardId = serde_json::from_value(action["card"].clone()).unwrap();
        cards::metadata(card).kind == CardKind::Occupation
    }));
    reject(
        game,
        0,
        "school-mandatory-improvement-after-replacement",
        json!({"type":"finish_action","player":0}),
    );
    let observer = game.cli_for(1, &["show"]);
    let expected: Vec<_> = foreign_hand
        .iter()
        .filter(|card| *card != TEACHER)
        .collect();
    assert_eq!(observer["cards"]["hand"], json!(expected));
    assert_eq!(observer["legal_actions"], json!([]));
    assert!(
        !observer.to_string().contains(occupation),
        "another seat saw the private occupation choice"
    );
    reject(
        game,
        0,
        "school-already-selected",
        json!({"type":"use_schoolhouse","player":0}),
    );
    game.observation["pending"]["action_event_id"].clone()
}

#[test]
fn schoolhouse_normal_e_cz_deal_preserves_cost_source_optional_finish_retry_undo_and_public_replay()
{
    let (mut game, occupation, foreign_hand) = normal_deal();
    reject(
        &mut game,
        0,
        "school-before-ownership",
        json!({"type":"use_schoolhouse","player":0}),
    );
    turn(&mut game, 1, 0, 0);
    place(&mut game, "p5_wood_4");
    turn(&mut game, 1, 1, 0);
    place(&mut game, "occupation");
    choose(
        &mut game,
        1,
        TEACHER,
        json!({"kind":"resources"}),
        "school-teacher",
    );
    drive_until(&mut game, settled);
    let teacher = body(&game.observation, 1, TEACHER);
    let discount_source = json!({"kind":"physical","source":{"card":TEACHER,"owner":1,"activation_event_id":teacher["operation"]["event_id"]}});
    turn(&mut game, 1, 0, 1);
    place(&mut game, "p5_clay_3");
    turn(&mut game, 2, 0, 0);
    assert_eq!(stock(&game.observation, 0, "wood"), 4);
    assert_eq!(stock(&game.observation, 0, "clay"), 3);
    place(&mut game, "starting_player");
    choose(
        &mut game,
        0,
        SCHOOL,
        json!({"kind":"resources"}),
        "school-construction",
    );
    drive_until(&mut game, settled);
    assert!(owned(&game.observation, 0, SCHOOL));
    assert_eq!(stock(&game.observation, 0, "wood"), 3);
    assert_eq!(stock(&game.observation, 0, "clay"), 2);
    let school = body(&game.observation, 0, SCHOOL);
    assert_eq!(school["card"]["payment"], json!({"wood":1,"clay":1}));
    let source =
        json!({"card":SCHOOL,"owner":0,"event_id":school["operation"]["event_id"],"round":2});
    turn(&mut game, 2, 0, 1);
    let before = game.observation.clone();
    let before_record = game.cli(&["record"]);
    let before_save = fs::read(&game.save).unwrap();
    let before_state = serde_json::to_value(recovered_core(&game)).unwrap()["state"].clone();
    let before_views: Vec<_> = (0..5).map(|viewer| observe(&mut game, viewer)).collect();
    reject(
        &mut game,
        0,
        "school-without-opportunity",
        json!({"type":"use_schoolhouse","player":0}),
    );

    let action = replacement(&mut game, "school-full-fee", &occupation, &foreign_hand);
    let discount = json!({"kind":"occupation_fee_discount","source":discount_source});
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| {
                command["type"] == "choose_card"
                    && command["card"] == occupation
                    && command["cost"] == discount
            })
    );
    choose(
        &mut game,
        0,
        &occupation,
        json!({"kind":"resources"}),
        "school-paid-occupation",
    );
    drive_until(&mut game, |view| {
        view["pending"]["next_stage"] == "card_payment_body" && view["lifecycle"].is_null()
    });
    assert_eq!(
        game.observation["pending"]["card"]["payment"],
        json!({"food":1})
    );
    assert_eq!(
        stock(&game.observation, 0, "food"),
        stock(&before, 0, "food")
    );
    retry(&mut game, 0, &["advance", "--id", "school-food-payment"]);
    assert_eq!(
        stock(&game.observation, 0, "food"),
        stock(&before, 0, "food") - 1
    );
    assert!(!owned(&game.observation, 0, &occupation));
    drive_until(&mut game, settled);
    assert!(owned(&game.observation, 0, &occupation));
    let paid = body(&game.observation, 0, &occupation);
    assert_eq!(paid["operation"]["parent_event_id"], action);
    assert_eq!(paid["card"]["payment"], json!({"food":1}));
    assert_eq!(
        paid["card"]["school_replacement"],
        json!({"source":source,"opportunity":{"kind":"major_or_minor","major_food_cost":0}})
    );
    assert!(paid["card"]["occupation_fee_discount"].is_null());
    assert_eq!(
        stock(&game.observation, 1, "food"),
        stock(&before, 1, "food")
    );
    replay(&mut game);
    let mut paid_game = game;
    let mut game = saved_branch(&before_save, &before);

    replacement(
        &mut game,
        "school-discount-choice",
        &occupation,
        &foreign_hand,
    );
    let mut forged = discount.clone();
    forged["source"]["source"]["card"] = json!(SCHOOL);
    reject(
        &mut game,
        0,
        "school-invalid-fee-source",
        json!({"type":"choose_card","player":0,"card":occupation,"cost":forged}),
    );
    choose(
        &mut game,
        0,
        &occupation,
        discount,
        "school-discount-occupation",
    );
    drive_until(&mut game, settled);
    let discounted = body(&game.observation, 0, &occupation);
    assert_eq!(discounted["card"]["payment"], json!({}));
    assert_eq!(
        discounted["card"]["occupation_fee_discount"],
        discount_source
    );
    assert_eq!(discounted["card"]["school_replacement"]["source"], source);
    assert_eq!(
        stock(&game.observation, 0, "food"),
        stock(&before, 0, "food")
    );
    assert_eq!(
        stock(&game.observation, 1, "food"),
        stock(&before, 1, "food") + 1
    );
    assert!(owned(&game.observation, 0, &occupation));
    assert!(game.observation["undo_available_for"].is_null());
    reject(
        &mut game,
        0,
        "school-undo-after-foreign-teacher",
        json!({"type":"undo","player":0}),
    );
    replay(&mut game);
    turn(&mut game, 3, 0, 0);
    let optional_before = game.cli_for(0, &["show"]);
    let optional_record = game.cli(&["record"]);
    let optional_state = serde_json::to_value(recovered_core(&game)).unwrap()["state"].clone();
    let optional_views: Vec<_> = (0..5).map(|viewer| observe(&mut game, viewer)).collect();
    place(&mut game, "starting_player");
    assert!(
        game.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["type"] == "finish_action")
    );
    retry(
        &mut game,
        0,
        &[
            "use-schoolhouse",
            "--player",
            "0",
            "--id",
            "school-optional-choice",
        ],
    );
    let optional_actions = game.observation["legal_actions"].as_array().unwrap();
    assert!(
        optional_actions
            .iter()
            .any(|action| action["type"] == "finish_action")
    );
    assert!(
        optional_actions
            .iter()
            .any(|action| action["type"] == "choose_card")
    );
    assert!(
        optional_actions
            .iter()
            .filter(|action| action["type"] == "choose_card")
            .all(|action| {
                let card: CardId = serde_json::from_value(action["card"].clone()).unwrap();
                cards::metadata(card).kind == CardKind::Occupation
            })
    );
    retry(
        &mut game,
        0,
        &[
            "finish-action",
            "--player",
            "0",
            "--id",
            "school-optional-finish",
        ],
    );
    drive_until(&mut game, settled);
    let optional_after = game.cli_for(0, &["show"]);
    assert_eq!(optional_after["cards"], optional_before["cards"]);
    assert_eq!(
        optional_after["players"][0]["inventory"],
        optional_before["players"][0]["inventory"]
    );
    replay(&mut game);
    undo(
        &mut paid_game,
        0,
        &before_state,
        &before_views,
        &before_record,
        "school-undo-full-fee",
    );
    undo(
        &mut game,
        0,
        &optional_state,
        &optional_views,
        &optional_record,
        "school-undo-optional-finish",
    );
    let saved: Value = serde_json::from_slice(&fs::read(&game.save).unwrap()).unwrap();
    assert_eq!(
        saved["recovery_commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["id"] == "school-discount-choice")
            .count(),
        1
    );
    let record = game.cli(&["record"]);
    let uses: Vec<_> = record["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "use_schoolhouse")
        .collect();
    assert_eq!(uses.len(), 1);
    assert_eq!(
        uses[0]["command"],
        json!({"type":"use_schoolhouse","player":0})
    );
    game.restart();
}
