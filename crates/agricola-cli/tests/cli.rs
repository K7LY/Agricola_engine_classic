use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct GameFile {
    directory: PathBuf,
    save: PathBuf,
}

impl GameFile {
    fn empty() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "agricola-cli-test-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        Self {
            save: directory.join("game.json"),
            directory,
        }
    }

    fn new() -> Self {
        let game = Self::empty();
        game.ok(&["new", "--seed", "9137"]);
        game
    }

    fn process(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_agricola"));
        command.arg("--save").arg(&self.save);
        command
    }

    fn run(&self, args: &[&str], expected_success: bool) -> Value {
        let output = self.process().args(args).output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        let response: Value = serde_json::from_str(&text).unwrap_or_else(|error| {
            panic!(
                "invalid JSON: {error}; stdout={text}; stderr={:?}",
                output.stderr
            )
        });
        assert_eq!(output.status.success(), expected_success, "{response}");
        assert_eq!(response["ok"], expected_success, "{response}");
        response
    }

    fn ok(&self, args: &[&str]) -> Value {
        self.run(args, true)["result"].clone()
    }

    fn bytes(&self) -> Vec<u8> {
        fs::read(&self.save).unwrap()
    }

    fn log(&self) -> Vec<Value> {
        let save: Value = serde_json::from_slice(&self.bytes()).unwrap();
        save["recovery_commands"].as_array().unwrap().clone()
    }

    fn place(&self, id: &str) -> Value {
        self.ok(&[
            "place", "--player", "0", "--worker", "0", "--space", "forest", "--id", id,
        ])
    }
}

fn replay_view(mut observation: Value) -> Value {
    observation["undo_available_for"] = Value::Null;
    observation
}

fn finish_pending(game: &GameFile, prefix: &str) -> Value {
    let mut observation = game.ok(&["show"]);
    for index in 0..32 {
        if observation["pending"].is_null() {
            return observation;
        }
        observation =
            game.ok(&["advance", "--id", &format!("{prefix}-{index}")])["observation"].clone();
    }
    panic!("operation did not finish: {observation}");
}

impl Drop for GameFile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn player_scoped_cli_and_protocol_hide_foreign_card_choices() {
    let seed = (0..100)
        .find(|seed| {
            agricola_core::Game::new(*seed, 1)
                .unwrap()
                .legal_actions()
                .iter()
                .any(|command| {
                    matches!(command,
                    agricola_core::Command::Place { space, .. } if space == "occupation")
                })
        })
        .expect("a seeded hand with a supported occupation");
    let game = GameFile::empty();
    game.ok(&["new", "--seed", &seed.to_string(), "--starting-player", "1"]);
    assert_eq!(game.ok(&["actions"]), json!([]));
    assert_eq!(game.ok(&["recommend"]), Value::Null);
    game.ok(&[
        "place",
        "--player",
        "1",
        "--worker",
        "0",
        "--space",
        "occupation",
        "--id",
        "occupation",
    ]);
    for step in 0..20 {
        let actions = game.ok(&["--viewer", "1", "actions"]);
        if !actions
            .as_array()
            .unwrap()
            .contains(&json!({"type":"advance"}))
        {
            break;
        }
        game.ok(&["advance", "--id", &format!("advance-{step}")]);
    }
    let owner_choices = game.ok(&["--viewer", "1", "actions"]);
    assert!(
        owner_choices
            .as_array()
            .unwrap()
            .iter()
            .any(|choice| choice["type"] == "choose_card")
    );
    let owner_hint = game.ok(&["--viewer", "1", "recommend"]);
    assert!(owner_choices.as_array().unwrap().contains(&owner_hint));
    for viewer in [0, 2, 3, 4] {
        let viewer = viewer.to_string();
        assert_eq!(game.ok(&["--viewer", &viewer, "actions"]), json!([]));
        assert_eq!(game.ok(&["--viewer", &viewer, "recommend"]), Value::Null);
        let observation = game.ok(&["--viewer", &viewer, "show"]);
        assert_eq!(observation["decision_player"], 1);
        assert_eq!(observation["legal_actions"], json!([]));
    }
    let before = game.bytes();
    let requests = [
        json!({"id":"owner-actions","method":"actions","player":1}),
        json!({"id":"owner-hint","method":"recommend","player":1}),
        json!({"id":"foreign-actions","method":"actions","player":0}),
        json!({"id":"foreign-hint","method":"recommend","player":0}),
        json!({"id":"missing-actions-player","method":"actions"}),
        json!({"id":"missing-hint-player","method":"recommend"}),
        json!({"id":"invalid-actions-player","method":"actions","player":5}),
        json!({"id":"invalid-hint-player","method":"recommend","player":5}),
        json!({"id":"still-running","method":"observe","player":1}),
    ];
    let mut server = Server(
        game.process()
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    for request in &requests {
        writeln!(server.0.stdin.as_mut().unwrap(), "{request}").unwrap();
    }
    drop(server.0.stdin.take());
    let responses: Vec<Value> = BufReader::new(server.0.stdout.take().unwrap())
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    assert!(server.0.wait().unwrap().success());
    assert_eq!(responses.len(), requests.len());
    for (index, (request, response)) in requests.iter().zip(&responses).enumerate() {
        assert_eq!(response["id"], request["id"]);
        assert_eq!(response["ok"], !(4..8).contains(&index), "{response}");
    }
    assert_eq!(responses[0]["result"], owner_choices);
    assert_eq!(responses[1]["result"], owner_hint);
    assert_eq!(responses[2]["result"], json!([]));
    assert_eq!(responses[3]["result"], Value::Null);
    assert_eq!(responses[8]["result"]["decision_player"], 1);
    assert_eq!(game.bytes(), before);
}

#[test]
fn creation_never_overwrites_an_existing_game() {
    let game = GameFile::new();
    game.place("placement");
    let before = game.bytes();
    game.run(&["new", "--seed", "42"], false);
    assert_eq!(game.bytes(), before);
}

#[test]
fn rejected_commands_leave_the_durable_game_unchanged() {
    let game = GameFile::new();
    let before = game.bytes();
    game.run(
        &[
            "place",
            "--player",
            "1",
            "--worker",
            "0",
            "--space",
            "forest",
            "--id",
            "wrong-player",
        ],
        false,
    );
    game.run(&["command", "--id", "bad-json", "--json", "{"], false);
    game.run(
        &[
            "place",
            "--player",
            "0",
            "--worker",
            "0",
            "--space",
            "no-such-space",
            "--id",
            "bad-space",
        ],
        false,
    );
    assert_eq!(game.bytes(), before);
    assert!(game.log().is_empty());
}

#[test]
fn retries_are_idempotent_but_reusing_an_id_for_another_command_fails() {
    let game = GameFile::new();
    game.place("placement");
    let before = game.bytes();
    let state = game.ok(&["show"]);
    game.place("placement");
    assert_eq!(game.bytes(), before);
    assert_eq!(game.ok(&["show"]), state);
    assert_eq!(game.log().len(), 1);
    game.run(&["advance", "--id", "placement"], false);
    assert_eq!(game.bytes(), before);
}

#[test]
fn an_in_flight_operation_resumes_and_replays_across_processes() {
    let game = GameFile::new();
    let placed = game.place("placement")["observation"].clone();
    assert_eq!(game.ok(&["show"]), placed);
    let mut latest = placed;
    let mut normalized_replay = None;
    for index in 0..3 {
        latest = game.ok(&["advance", "--id", &format!("advance-{index}")])["observation"].clone();
        assert_eq!(game.ok(&["show"]), latest);
        let replay = game.ok(&["replay"])["observation"].clone();
        assert!(replay["pending"].is_null());
        assert_eq!(replay["current_player"], 1);
        if let Some(expected) = &normalized_replay {
            assert_eq!(&replay, expected);
        } else {
            normalized_replay = Some(replay);
        }
    }
    assert_eq!(game.log().len(), 4);
    let completed = game.ok(&["auto", "--stop-at-work-end"])["observation"].clone();
    assert_ne!(completed, latest);
    let replay = game.ok(&["replay"])["observation"].clone();
    assert_eq!(replay["round"], 2);
    assert_eq!(replay["phase"], "work");
    assert!(replay["pending"].is_null());
}

#[test]
fn invalid_viewers_cannot_commit_commands_or_create_games() {
    let empty = GameFile::empty();
    empty.run(&["--viewer", "5", "new"], false);
    assert!(!empty.save.exists());

    let game = GameFile::new();
    let before = game.bytes();
    game.run(
        &[
            "--viewer",
            "5",
            "place",
            "--player",
            "0",
            "--worker",
            "0",
            "--space",
            "forest",
            "--id",
            "wrong-viewer",
        ],
        false,
    );
    game.run(&["--viewer", "5", "auto"], false);
    assert_eq!(game.bytes(), before);
}

#[test]
fn undo_restores_received_goods_workers_and_space_after_restart() {
    let game = GameFile::new();
    let initial = game.ok(&["show"]);
    game.place("placement");
    let mut received = false;
    for index in 0..24 {
        let observation =
            game.ok(&["advance", "--id", &format!("advance-{index}")])["observation"].clone();
        if observation["players"][0]["inventory"] != initial["players"][0]["inventory"] {
            received = true;
            break;
        }
    }
    assert!(received, "the test must reach actual receipt before undo");
    let restored =
        game.ok(&["undo", "--player", "0", "--id", "undo-receipt"])["observation"].clone();
    assert_eq!(restored, initial);
    assert_eq!(
        game.ok(&["replay"])["observation"],
        replay_view(initial.clone())
    );
    let before_retry = game.bytes();
    game.ok(&["undo", "--player", "0", "--id", "undo-receipt"]);
    assert_eq!(game.bytes(), before_retry);
    assert_eq!(game.ok(&["show"]), initial);
}

fn assert_no_private_setup(value: &Value) {
    match value {
        Value::Object(fields) => {
            for (key, child) in fields {
                assert!(
                    !matches!(
                        key.as_str(),
                        "seed" | "future_deck" | "round_deck" | "round_order"
                    ),
                    "private setup field leaked: {key}"
                );
                assert_no_private_setup(child);
            }
        }
        Value::Array(items) => items.iter().for_each(assert_no_private_setup),
        _ => {}
    }
}

#[test]
fn observations_are_public_views_and_read_operations_do_not_write() {
    let game = GameFile::new();
    let before = game.bytes();
    for player in 0..5 {
        assert_no_private_setup(&game.ok(&["--viewer", &player.to_string(), "show"]));
    }
    game.ok(&["actions"]);
    game.ok(&["recommend"]);
    game.ok(&["replay"]);
    assert_eq!(game.bytes(), before);
}

#[test]
fn json_lines_reports_errors_then_continues_with_correlated_replies() {
    let game = GameFile::new();
    let initial = game.ok(&["show"]);
    let before = game.bytes();
    let mut server = Server(
        game.process()
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    {
        let input = server.0.stdin.as_mut().unwrap();
        writeln!(input, "{{malformed").unwrap();
        writeln!(input, "{}", json!({"id":"unknown", "method":"unsupported"})).unwrap();
        writeln!(input, "{}", json!({"id":"bad-viewer", "method":"apply", "viewer":5, "command":{"type":"place", "player":0, "worker":0, "space":"forest"}})).unwrap();
        writeln!(
            input,
            "{}",
            json!({"id":"observation", "method":"observe", "player":0})
        )
        .unwrap();
    }
    drop(server.0.stdin.take());
    let lines: Vec<Value> = BufReader::new(server.0.stdout.take().unwrap())
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    assert!(server.0.wait().unwrap().success());
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0]["ok"], false);
    assert_eq!(lines[0]["id"], Value::Null);
    assert_eq!(lines[1]["id"], "unknown");
    assert_eq!(lines[1]["ok"], false);
    assert_eq!(lines[2]["id"], "bad-viewer");
    assert_eq!(lines[2]["ok"], false);
    assert_eq!(lines[3]["id"], "observation");
    assert_eq!(lines[3]["ok"], true);
    assert_eq!(lines[3]["result"], initial);
    assert_eq!(game.bytes(), before);
}

#[test]
fn an_open_server_excludes_other_processes_until_it_exits() {
    let game = GameFile::new();
    let before = game.bytes();
    let mut server = Server(
        game.process()
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut output = BufReader::new(server.0.stdout.take().unwrap());
    writeln!(
        server.0.stdin.as_mut().unwrap(),
        "{}",
        json!({"id":"ready", "method":"observe", "player":0})
    )
    .unwrap();
    server.0.stdin.as_mut().unwrap().flush().unwrap();
    let mut response = String::new();
    output.read_line(&mut response).unwrap();
    let ready: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(ready["ok"], true);
    game.run(&["auto", "--steps", "1"], false);
    assert_eq!(game.bytes(), before);
    drop(server);
    game.place("after-server-exit");
    assert_eq!(game.log().len(), 1);
}

#[test]
fn baseline_can_stop_after_ten_placements_before_round_continuation() {
    let game = GameFile::new();
    let completed = game.ok(&["auto", "--stop-at-work-end"]);
    let placements = game
        .log()
        .iter()
        .filter(|record| record["command"]["type"] == "place")
        .count();
    assert_eq!(placements, 10);
    assert_eq!(completed["observation"]["phase"], "work_phase_complete");
    assert_eq!(game.ok(&["recommend"]), json!({"type": "advance"}));
    let before = game.bytes();
    let again = game.ok(&["auto", "--stop-at-work-end"]);
    assert_eq!(again["commands_applied"], 0);
    assert_eq!(again["observation"], completed["observation"]);
    assert_eq!(game.bytes(), before);
    let replay = game.ok(&["replay"])["observation"].clone();
    assert_eq!(replay["round"], 2);
    assert_eq!(replay["phase"], "work");
    assert!(replay["pending"].is_null());
}

#[test]
fn partial_and_completed_undos_remove_the_abandoned_branch_from_the_record() {
    for complete in [false, true] {
        let game = GameFile::new();
        game.place("abandoned-place");
        game.ok(&["advance", "--id", "abandoned-advance"]);
        if complete {
            let observation = finish_pending(&game, "abandoned-rest");
            assert_eq!(observation["current_player"], 1);
        }
        game.ok(&["undo", "--player", "0", "--id", "cancel"]);
        let record = game.ok(&["record"]);
        assert_eq!(record["seed"], 9137);
        assert_eq!(record["starting_player"], 0);
        assert_eq!(record["commands"], json!([]));
        assert_eq!(game.ok(&["replay"])["record"], record);
        // Recovery keeps exactly-once receipts; the exported played sequence does not.
        assert!(
            game.log()
                .iter()
                .any(|entry| entry["command"]["type"] == "undo")
        );
        let before = game.bytes();
        game.place("abandoned-place");
        game.ok(&["advance", "--id", "abandoned-advance"]);
        game.ok(&["undo", "--player", "0", "--id", "cancel"]);
        assert_eq!(game.bytes(), before);
        assert_eq!(game.ok(&["record"]), record);
    }
}

#[test]
fn an_alternative_after_undo_replays_only_the_final_played_sequence() {
    let game = GameFile::new();
    game.place("abandoned-place");
    finish_pending(&game, "abandoned-advance");
    game.ok(&["undo", "--player", "0", "--id", "cancel"]);
    let alternative = game
        .ok(&["actions"])
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["type"] == "place" && command["space"] != "forest")
        .unwrap()
        .clone();
    game.ok(&[
        "command",
        "--id",
        "alternative",
        "--json",
        &alternative.to_string(),
    ]);
    let completed = game.ok(&["auto", "--stop-at-work-end"])["observation"].clone();
    let record = game.ok(&["record"]);
    let commands = record["commands"].as_array().unwrap();
    assert_eq!(commands[0]["id"], "alternative");
    assert_eq!(commands[0]["command"], alternative);
    assert_eq!(commands[0]["source"], "human");
    assert!(commands[1..].iter().all(|entry| entry["source"] == "bot"));
    assert!(
        commands
            .iter()
            .all(|entry| entry["command"]["type"] != "undo"
                && !entry["id"].as_str().unwrap().starts_with("abandoned")
                && entry["id"] != "cancel")
    );
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry["command"]["type"] == "place")
            .count(),
        10
    );
    let replay = game.ok(&["replay"]);
    assert_eq!(replay["record"], record);
    assert_eq!(completed["phase"], "work_phase_complete");
    assert_eq!(replay["observation"]["round"], 2);
    assert_eq!(replay["observation"]["phase"], "work");
    assert!(replay["observation"]["pending"].is_null());
}

#[test]
fn bot_undo_is_rejected_through_both_cli_command_forms_without_mutation() {
    let game = GameFile::new();
    game.place("human-place");
    assert_eq!(game.ok(&["show"])["undo_available_for"], 0);
    assert_eq!(
        game.ok(&["--bot", "show"])["undo_available_for"],
        Value::Null
    );
    let before = game.bytes();
    game.run(
        &["--bot", "undo", "--player", "0", "--id", "bot-undo"],
        false,
    );
    game.run(
        &[
            "--bot",
            "command",
            "--id",
            "bot-json-undo",
            "--json",
            r#"{"type":"undo","player":0}"#,
        ],
        false,
    );
    assert_eq!(game.bytes(), before);
    // Merely observing as a bot does not revoke a human's checkpoint.
    game.ok(&["undo", "--player", "0", "--id", "human-undo"]);
}

#[test]
fn a_bot_json_lines_session_rejects_undo_and_continues_with_a_bot_view() {
    let game = GameFile::new();
    game.place("human-place");
    let before = game.bytes();
    let mut server = Server(
        game.process()
            .args(["--bot", "serve"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    {
        let input = server.0.stdin.as_mut().unwrap();
        writeln!(
            input,
            "{}",
            json!({"id":"bot-undo","method":"apply","command":{"type":"undo","player":0}})
        )
        .unwrap();
        writeln!(
            input,
            "{}",
            json!({"id":"view","method":"observe","player":0})
        )
        .unwrap();
    }
    drop(server.0.stdin.take());
    let lines: Vec<Value> = BufReader::new(server.0.stdout.take().unwrap())
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    assert!(server.0.wait().unwrap().success());
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["id"], "bot-undo");
    assert_eq!(lines[0]["ok"], false);
    assert_eq!(lines[1]["id"], "view");
    assert_eq!(lines[1]["ok"], true);
    assert_eq!(lines[1]["result"]["undo_available_for"], Value::Null);
    assert_eq!(game.bytes(), before);
}

#[test]
fn bot_placements_and_continuations_remain_unundoable_after_reload() {
    let bot_placement = GameFile::new();
    bot_placement.ok(&[
        "--bot",
        "place",
        "--player",
        "0",
        "--worker",
        "0",
        "--space",
        "forest",
        "--id",
        "bot-place",
    ]);
    assert_eq!(bot_placement.log()[0]["source"], "bot");
    assert_eq!(
        bot_placement.ok(&["show"])["undo_available_for"],
        Value::Null
    );
    let before = bot_placement.bytes();
    bot_placement.run(&["undo", "--player", "0", "--id", "human-undo"], false);
    assert_eq!(bot_placement.bytes(), before);

    for explicit_bot in [false, true] {
        let game = GameFile::new();
        game.place("human-place");
        if explicit_bot {
            game.ok(&["--bot", "advance", "--id", "bot-advance"]);
        } else {
            game.ok(&["auto", "--steps", "1"]);
        }
        assert_eq!(game.log()[0]["source"], "human");
        assert_eq!(game.log()[1]["source"], "bot");
        assert_eq!(game.ok(&["show"])["undo_available_for"], Value::Null);
        let before = game.bytes();
        game.run(&["undo", "--player", "0", "--id", "human-undo"], false);
        assert_eq!(game.bytes(), before);
    }
}

#[test]
fn automatic_play_never_creates_a_human_undo_checkpoint() {
    let game = GameFile::new();
    let completed = game.ok(&["auto", "--stop-at-work-end"])["observation"].clone();
    assert_eq!(completed["undo_available_for"], Value::Null);
    assert!(game.log().iter().all(|entry| entry["source"] == "bot"));
    let before = game.bytes();
    game.run(&["undo", "--player", "4", "--id", "undo-last-bot"], false);
    assert_eq!(game.bytes(), before);
    assert_eq!(game.ok(&["show"])["undo_available_for"], Value::Null);
}
