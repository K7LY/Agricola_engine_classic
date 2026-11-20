use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_GAME: AtomicU64 = AtomicU64::new(0);

struct GameFile {
    directory: PathBuf,
    path: PathBuf,
    sequence: AtomicU64,
    bot: bool,
}
impl GameFile {
    fn new(bot: bool) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "agricola-farm-cli-{}-{}",
            std::process::id(),
            NEXT_GAME.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let game = Self {
            path: directory.join("game.json"),
            directory,
            sequence: AtomicU64::new(0),
            bot,
        };
        game.ok(&["new", "--seed", "9137"]);
        game
    }
    fn run(&self, args: &[&str], success: bool) -> Value {
        let mut command = Command::new(env!("CARGO_BIN_EXE_agricola"));
        command.arg("--save").arg(&self.path);
        if self.bot {
            command.arg("--bot");
        }
        let output = command.args(args).output().unwrap();
        let response: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "non-JSON response {error}: stdout={:?}; stderr={:?}",
                output.stdout, output.stderr
            )
        });
        assert_eq!(output.status.success(), success, "{response}");
        assert_eq!(response["ok"], success, "{response}");
        response
    }
    fn ok(&self, args: &[&str]) -> Value {
        self.run(args, true)["result"].clone()
    }
    fn apply(&self, command: Value, success: bool) -> Value {
        let id = format!(
            "farm-command-{}",
            self.sequence.fetch_add(1, Ordering::Relaxed)
        );
        self.run(
            &["command", "--id", &id, "--json", &command.to_string()],
            success,
        )
    }
    fn place(&self, player: usize, worker: usize, space: &str) {
        self.apply(
            json!({"type":"place","player":player,"worker":worker,"space":space}),
            true,
        );
    }
    fn choose(&self, player: usize, plan: Value) -> Value {
        self.apply(
            json!({"type":"choose_farm","player":player,"plan":plan}),
            true,
        )["result"]["observation"]
            .clone()
    }
    fn advance(&self) -> Value {
        self.apply(json!({"type":"advance"}), true)["result"]["observation"].clone()
    }
    fn reach_choice(&self) -> Value {
        let mut observation = self.ok(&["show"]);
        for _ in 0..24 {
            if observation["pending"]["next_stage"] == "action_choice" {
                return observation;
            }
            assert!(
                !observation["pending"].is_null(),
                "action ended without a decision"
            );
            observation = self.advance();
        }
        panic!("choice was never reached: {observation}");
    }
    fn finish(&self) -> Value {
        let mut observation = self.ok(&["show"]);
        for _ in 0..64 {
            if observation["pending"].is_null() {
                return observation;
            }
            assert_ne!(
                observation["pending"]["next_stage"], "action_choice",
                "a farm decision is still required"
            );
            observation = self.advance();
        }
        panic!("operation failed to finish: {observation}");
    }
    fn bytes(&self) -> Vec<u8> {
        fs::read(&self.path).unwrap()
    }
}
impl Drop for GameFile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}
fn without_undo(mut observation: Value) -> Value {
    observation["undo_available_for"] = Value::Null;
    observation["undo_barrier_warning"] = Value::Null;
    observation
}
fn events_for<'a>(observation: &'a Value, target: &str) -> Vec<&'a Value> {
    observation["trace"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["operation"]["target"] == target)
        .collect()
}

#[test]
fn free_plowing_resumes_replays_and_undo_removes_farm_and_played_commands() {
    let game = GameFile::new(false);
    let initial = game.ok(&["show"]);
    game.place(0, 0, "plow_field");
    game.reach_choice();
    let mut observation = game.choose(
        0,
        json!({"type":"plow","source":{"kind":"ordinary"},"cells":[2]}),
    );
    assert_eq!(observation["pending"]["next_stage"], "farm_before");
    while !observation["pending"].is_null() {
        // Every command uses a fresh CLI process. Public replay intentionally
        // runs the automatic remainder to the next decision instead of
        // restoring this exact in-flight stage.
        assert_eq!(game.ok(&["show"]), observation);
        let replay = game.ok(&["replay"])["observation"].clone();
        assert!(replay["pending"].is_null());
        assert_eq!(replay["current_player"], 1);
        assert_eq!(
            replay["players"][0]["farm"]["cells"][2],
            json!({"kind":"field","id":1,"stacks":[]})
        );
        observation = game.advance();
    }
    assert_eq!(
        observation["players"][0]["farm"]["cells"][2],
        json!({"kind":"field","id":1,"stacks":[]})
    );
    assert_eq!(
        observation["players"][0]["inventory"],
        initial["players"][0]["inventory"]
    );
    assert!(events_for(&observation, "goods-pay").is_empty());
    let plows = events_for(&observation, "field-plow");
    assert_eq!(plows.len(), 3);
    assert_eq!(
        plows
            .iter()
            .map(|event| event["boundary"].clone())
            .collect::<Vec<_>>(),
        vec![json!("before"), Value::Null, json!("after")]
    );
    assert_eq!(
        game.ok(&["replay"])["observation"],
        without_undo(observation.clone())
    );
    // Legacy public records and CLI recovery commands omitted room_costs.
    let mut legacy_record = game.ok(&["record"]);
    for entry in legacy_record["commands"].as_array_mut().unwrap() {
        if entry["command"]["type"] == "choose_farm" {
            entry["command"]
                .as_object_mut()
                .unwrap()
                .remove("room_costs");
        }
    }
    let legacy_path = game.directory.join("legacy-record.json");
    fs::write(&legacy_path, serde_json::to_vec(&legacy_record).unwrap()).unwrap();
    assert_eq!(
        game.ok(&["replay", "--record", legacy_path.to_str().unwrap()])["observation"],
        without_undo(observation.clone())
    );
    let mut legacy_save: Value = serde_json::from_slice(&game.bytes()).unwrap();
    for entry in legacy_save["recovery_commands"].as_array_mut().unwrap() {
        if entry["command"]["type"] == "choose_farm" {
            entry["command"]
                .as_object_mut()
                .unwrap()
                .remove("room_costs");
        }
    }
    fs::write(&game.path, serde_json::to_vec(&legacy_save).unwrap()).unwrap();
    assert_eq!(game.ok(&["show"]), observation);
    let record = game.ok(&["record"]);
    assert!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["command"]["type"] == "choose_farm")
    );
    game.apply(json!({"type":"undo","player":0}), true);
    let restored = game.ok(&["show"]);
    assert_eq!(
        restored["players"][0]["farm"],
        initial["players"][0]["farm"]
    );
    assert_eq!(restored["trace"], json!([]));
    assert_eq!(game.ok(&["record"])["commands"], json!([]));
    assert_eq!(game.ok(&["replay"])["observation"], without_undo(restored));
}

#[test]
fn rejected_farm_choices_and_unanswered_advance_never_change_the_save() {
    let game = GameFile::new(false);
    game.place(0, 0, "plow_field");
    let choice = game.reach_choice();
    let before = game.bytes();
    let advance = game.apply(json!({"type":"advance"}), false);
    assert!(
        advance["error"]
            .as_str()
            .unwrap()
            .contains("choose a legal action plan")
    );
    let invalid = [
        json!({"type":"choose_farm","room_costs":[],"player":0,"plan":{"type":"plow","source":{"kind":"ordinary"},"cells":[0]}}),
        json!({"type":"choose_farm","room_costs":[],"player":0,"plan":{"type":"plow","source":{"kind":"ordinary"},"cells":[]}}),
        json!({"type":"choose_farm","room_costs":[],"player":1,"plan":{"type":"plow","source":{"kind":"ordinary"},"cells":[2]}}),
        json!({"type":"choose_farm","room_costs":[],"player":0,"plan":{"type":"plow","source":{"kind":"ordinary"},"cells":[15]}}),
        json!({"type":"choose_farm","room_costs":[],"player":0,"plan":{"type":"build","rooms":[],"stables":[2]}}),
    ];
    for command in invalid {
        game.apply(command, false);
        assert_eq!(game.bytes(), before);
        assert_eq!(game.ok(&["show"]), choice);
    }
    game.choose(
        0,
        json!({"type":"plow","source":{"kind":"ordinary"},"cells":[2]}),
    );
    assert_eq!(
        game.finish()["players"][0]["farm"]["cells"][2]["kind"],
        "field"
    );
}

#[test]
fn multiple_stables_pay_once_and_undo_restores_paid_wood_and_the_farm() {
    let game = GameFile::new(false);
    for (player, space) in ["p5_wood_4", "forest", "clay_pit", "reed_bank", "fishing"]
        .into_iter()
        .enumerate()
    {
        game.place(player, 0, space);
        game.finish();
    }
    let before = game.ok(&["show"]);
    let record_before = game.ok(&["record"]);
    assert_eq!(before["current_player"], 0);
    assert_eq!(before["players"][0]["inventory"]["wood"], 4);
    game.place(0, 1, "build_rooms_or_stables");
    game.reach_choice();
    game.choose(0, json!({"type":"build","rooms":[],"stables":[2,3]}));
    let observation = game.finish();
    assert_eq!(observation["players"][0]["farm"]["stables"], json!([2, 3]));
    assert!(observation["players"][0]["inventory"].get("wood").is_none());
    let payments = events_for(&observation, "goods-pay");
    assert_eq!(payments.len(), 3);
    assert_eq!(
        payments
            .iter()
            .map(|entry| entry["stage"].clone())
            .collect::<Vec<_>>(),
        vec![
            json!("payment_before"),
            json!("payment_body"),
            json!("payment_after")
        ]
    );
    let payment_id = payments[0]["operation"]["event_id"].clone();
    assert!(
        payments
            .iter()
            .all(|entry| entry["operation"]["event_id"] == payment_id
                && entry["farm"]["cost"] == json!({"wood":4}))
    );
    let builds = events_for(&observation, "stable-build");
    assert_eq!(
        builds
            .iter()
            .filter(|entry| entry["boundary"] == "after")
            .count(),
        1
    );
    assert_eq!(
        payments[0]["operation"]["parent_event_id"],
        builds[0]["operation"]["event_id"]
    );
    assert_eq!(
        game.ok(&["replay"])["observation"],
        without_undo(observation)
    );
    game.apply(json!({"type":"undo","player":0}), true);
    let restored = game.ok(&["show"]);
    assert_eq!(restored["players"][0]["farm"], before["players"][0]["farm"]);
    assert_eq!(
        restored["players"][0]["inventory"],
        before["players"][0]["inventory"]
    );
    assert_eq!(restored["trace"], before["trace"]);
    assert_eq!(game.ok(&["record"]), record_before);
}

#[test]
fn bot_can_choose_and_finish_a_farm_action_but_cannot_undo_it() {
    let game = GameFile::new(true);
    game.place(0, 0, "plow_field");
    game.reach_choice();
    game.choose(
        0,
        json!({"type":"plow","source":{"kind":"ordinary"},"cells":[2]}),
    );
    let observation = game.finish();
    assert_eq!(
        observation["players"][0]["farm"]["cells"][2]["kind"],
        "field"
    );
    assert!(observation["undo_available_for"].is_null());
    assert!(
        observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["type"] != "undo")
    );
    let before = game.bytes();
    let error = game.apply(json!({"type":"undo","player":0}), false);
    assert!(error["error"].as_str().unwrap().contains("bot"));
    assert_eq!(game.bytes(), before);
    let record = game.ok(&["record"]);
    assert!(
        record["commands"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["source"] == "bot" && entry["command"]["type"] != "undo")
    );
    assert_eq!(game.ok(&["replay"])["observation"], observation);
}
