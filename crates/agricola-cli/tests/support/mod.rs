//! Shared CLI transport for trusted tests that explicitly observe each acting seat.
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

/// Canonicalize runtime-ID namespaces while preserving every reference edge.
/// This compares causal topology instead of requiring allocator numbers to
/// match after a public-record replay.
#[allow(dead_code)]
pub fn canonical_replay_observation(mut value: Value) -> Value {
    fn walk(
        value: &mut Value,
        event_ids: &mut BTreeMap<u64, usize>,
        bundle_ids: &mut BTreeMap<u64, usize>,
        reservation_ids: &mut BTreeMap<u64, usize>,
    ) {
        match value {
            Value::Object(map) => {
                map.remove("undo_available_for");
                map.remove("undo_barrier_warning");
                let reservation_object = map.contains_key("source_played_round")
                    && map.contains_key("status")
                    || map.get("kind") == Some(&json!("reservation"));
                for (key, value) in map.iter_mut() {
                    let Some(raw) = value.as_u64() else {
                        continue;
                    };
                    let (namespace, ids) = if matches!(
                        key.as_str(),
                        "event_id"
                            | "parent_event_id"
                            | "work_turn_event_id"
                            | "action_event_id"
                            | "card_play_event_id"
                            | "take_event_id"
                            | "receive_event_id"
                            | "activation_event_id"
                            | "equipment_activation_event_id"
                            | "cause_event_id"
                            | "trigger_event_id"
                            | "opportunity_id"
                            | "opportunity_event_id"
                            | "source_activation_event_id"
                            | "frame_id"
                            | "instance_id"
                    ) {
                        ("event", &mut *event_ids)
                    } else if key == "bundle_id" {
                        ("bundle", &mut *bundle_ids)
                    } else if key == "reservation_id" || key == "id" && reservation_object {
                        ("reservation", &mut *reservation_ids)
                    } else {
                        continue;
                    };
                    let next = ids.len();
                    let canonical = *ids.entry(raw).or_insert(next);
                    *value = Value::String(format!("{namespace}:{canonical}"));
                }
                for value in map.values_mut() {
                    walk(value, event_ids, bundle_ids, reservation_ids);
                }
            }
            Value::Array(values) => values
                .iter_mut()
                .for_each(|value| walk(value, event_ids, bundle_ids, reservation_ids)),
            _ => {}
        }
    }
    walk(
        &mut value,
        &mut BTreeMap::new(),
        &mut BTreeMap::new(),
        &mut BTreeMap::new(),
    );
    value
}

struct Server {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.input.take();
        let _ = self.child.wait();
    }
}

pub struct Game {
    directory: PathBuf,
    pub save: PathBuf,
    server: Option<Server>,
    next_id: u64,
    viewer: usize,
    bot: bool,
    pub observation: Value,
}
impl Game {
    pub fn new() -> Self {
        Self::new_with_seed(9137)
    }

    #[allow(dead_code)]
    pub fn new_with_seed(seed: u64) -> Self {
        Self::new_with_decks(seed, "e,i,k")
    }

    #[allow(dead_code)]
    pub fn new_with_decks(seed: u64, decks: &str) -> Self {
        Self::new_with_decks_and_starting_player(seed, decks, 0)
    }

    #[allow(dead_code)]
    pub fn new_with_decks_and_starting_player(
        seed: u64,
        decks: &str,
        starting_player: usize,
    ) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "agricola-cli-session-test-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let mut game = Self {
            save: directory.join("game.json"),
            directory,
            server: None,
            next_id: 0,
            viewer: 0,
            bot: false,
            observation: Value::Null,
        };
        game.observation = game.cli(&[
            "new",
            "--seed",
            &seed.to_string(),
            "--decks",
            decks,
            "--starting-player",
            &starting_player.to_string(),
        ]);
        game.start();
        game.observe_decision();
        game
    }

    fn start(&mut self) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_agricola"));
        command.arg("--save").arg(&self.save);
        if self.bot {
            command.arg("--bot");
        }
        let mut child = command
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        self.server = Some(Server {
            input: child.stdin.take(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        });
    }

    pub fn cli_for(&mut self, viewer: usize, args: &[&str]) -> Value {
        let running = self.server.take().is_some();
        let mut command = Command::new(env!("CARGO_BIN_EXE_agricola"));
        command
            .arg("--save")
            .arg(&self.save)
            .arg("--viewer")
            .arg(viewer.to_string());
        if self.bot {
            command.arg("--bot");
        }
        let output = command.args(args).output().unwrap();
        let response: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "{error}; stderr={}",
                String::from_utf8_lossy(&output.stderr)
            )
        });
        assert!(output.status.success(), "{response}");
        assert_eq!(response["ok"], true, "{response}");
        if running {
            self.start();
        }
        response["result"].clone()
    }

    /// Read or replay from the same seat as the cached observation.
    pub fn cli(&mut self, args: &[&str]) -> Value {
        self.cli_for(self.viewer, args)
    }

    /// Run a mutation with an explicit reply seat, then query the next decision.
    pub fn cli_apply_for(&mut self, viewer: usize, args: &[&str]) {
        let result = self.cli_for(viewer, args);
        self.viewer = viewer;
        self.observation = result["observation"].clone();
        self.observe_decision();
    }

    /// Raw protocol access intentionally does not change the cached observation.
    pub fn request(&mut self, request: Value) -> Value {
        let server = self.server.as_mut().unwrap();
        let input = server.input.as_mut().unwrap();
        writeln!(input, "{request}").unwrap();
        input.flush().unwrap();
        let mut line = String::new();
        assert!(
            server.output.read_line(&mut line).unwrap() > 0,
            "server exited"
        );
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["id"], request["id"]);
        response
    }

    pub fn observe_decision(&mut self) {
        let decision = self
            .observation
            .get("decision_player")
            .expect("observations must expose the public decision player");
        if decision.is_null() {
            return;
        }
        let player = decision.as_u64().expect("decision player is a seat index") as usize;
        if player != self.viewer {
            let response =
                self.request(json!({"id":"observe-decision","method":"observe","player":player}));
            assert_eq!(response["ok"], true, "{response}");
            self.viewer = player;
            self.observation = response["result"].clone();
            assert_eq!(self.observation["decision_player"], player);
        }
    }

    pub fn apply_id(&mut self, id: &str, command: Value) {
        let viewer = command["player"]
            .as_u64()
            .map(|player| player as usize)
            .unwrap_or(self.viewer);
        let response =
            self.request(json!({"id":id,"method":"apply","command":command,"viewer":viewer}));
        assert_eq!(response["ok"], true, "{response}");
        self.viewer = viewer;
        self.observation = response["result"]["observation"].clone();
        self.observe_decision();
    }

    pub fn apply(&mut self, command: Value) -> String {
        self.next_id += 1;
        let id = format!("session-test-{}", self.next_id);
        self.apply_id(&id, command);
        id
    }

    pub fn advance(&mut self) -> String {
        self.apply(json!({"type":"advance"}))
    }

    pub fn restart(&mut self) {
        self.server.take();
        self.start();
        let response =
            self.request(json!({"id":"restart-view","method":"observe","player":self.viewer}));
        assert_eq!(response["ok"], true, "{response}");
        assert!(
            response["result"] == self.observation,
            "restart changed the observation for viewer {}",
            self.viewer
        );
    }

    // Each integration test is a separate crate; only effect_cli changes source.
    #[allow(dead_code)]
    pub fn become_bot(&mut self) {
        self.server.take();
        self.bot = true;
        self.start();
        let response =
            self.request(json!({"id":"bot-observation","method":"observe","player":self.viewer}));
        assert_eq!(response["ok"], true, "{response}");
        self.observation = response["result"].clone();
        self.observe_decision();
    }

    pub fn settle(&mut self) {
        for _ in 0..80 {
            self.observe_decision();
            let actions = self.observation["legal_actions"].as_array().unwrap();
            if (self.observation["pending"].is_null() && self.observation["lifecycle"].is_null())
                || !actions.iter().any(|action| action["type"] == "advance")
            {
                return;
            }
            self.advance();
        }
        panic!("operation did not settle");
    }

    pub fn place(&mut self, space: &str) {
        self.observe_decision();
        let command = self.observation["legal_actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|action| action["type"] == "place" && action["space"] == space)
            .unwrap_or_else(|| panic!("{space} unavailable in round {}", self.observation["round"]))
            .clone();
        self.apply(command);
        self.settle();
    }

    pub fn choose_card(&mut self, card: &str) {
        self.apply(
            json!({"type":"choose_card","player":0,"card":card,"cost":{"kind":"resources"}}),
        );
    }

    pub fn owned(&self, card: &str) -> bool {
        self.observation["cards"]["owned"][0]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id == card)
    }
}
impl Drop for Game {
    fn drop(&mut self) {
        self.server.take();
        let _ = fs::remove_dir_all(&self.directory);
    }
}
