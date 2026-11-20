use agricola_core::{WorkerPlacement, WorkerRef};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct GameFile {
    directory: PathBuf,
    save: PathBuf,
}

impl GameFile {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "agricola-round-cli-test-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let game = Self {
            save: directory.join("game.json"),
            directory,
        };
        game.ok(&["new", "--seed", "9137"]);
        game
    }

    fn run(&self, args: &[&str], expected_success: bool) -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_agricola"))
            .arg("--save")
            .arg(&self.save)
            .args(args)
            .output()
            .unwrap();
        let response: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "invalid JSON: {error}; stdout={:?}; stderr={:?}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        });
        assert_eq!(output.status.success(), expected_success, "{response}");
        assert_eq!(response["ok"], expected_success, "{response}");
        response
    }

    fn ok(&self, args: &[&str]) -> Value {
        self.run(args, true)["result"].clone()
    }
}

impl Drop for GameFile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn space<'a>(observation: &'a Value, id: &str) -> &'a Value {
    observation["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|space| space["id"] == id)
        .unwrap()
}

fn finish_resolution(game: &GameFile, prefix: &str) -> Value {
    let mut observation = game.ok(&["show"]);
    for index in 0..64 {
        if observation["pending"].is_null() && observation["lifecycle"].is_null() {
            return observation;
        }
        observation =
            game.ok(&["advance", "--id", &format!("{prefix}-{index}")])["observation"].clone();
    }
    panic!("resolution did not complete: {observation}");
}

fn assert_same_observation(actual: &Value, expected: &Value) {
    let differing_fields: Vec<_> = expected
        .as_object()
        .unwrap()
        .keys()
        .filter(|field| actual[*field] != expected[*field])
        .collect();
    assert!(
        actual == expected,
        "observation differs in fields {differing_fields:?}"
    );
}

#[test]
fn auto_completes_fourteen_rounds_and_replays_the_final_record() {
    let game = GameFile::new();
    let result = game.ok(&["auto"]);
    let completed = &result["observation"];
    assert_eq!(completed["round"], 14);
    assert_eq!(completed["phase"], "game_complete");
    assert!(completed["pending"].is_null());
    assert!(completed["current_player"].is_null());
    assert!(completed["legal_actions"].as_array().unwrap().is_empty());
    assert_eq!(completed["outcome"]["scores"].as_array().unwrap().len(), 5);
    assert!(
        !completed["outcome"]["winners"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let record = game.ok(&["record"]);
    let commands = record["commands"].as_array().unwrap();
    assert!(!record.to_string().contains("allocator_start"));
    assert_eq!(
        commands
            .iter()
            .filter(|entry| entry["command"]["type"] == "feed")
            .count(),
        30,
        "each of the five players must resolve feeding in six harvests"
    );
    assert!(commands.iter().all(|entry| entry["source"] == "bot"
        && entry["command"]["type"] != "advance"
        && entry["command"]["type"] != "undo"));
    let replayed = game.ok(&["replay"]);
    assert_eq!(replayed["record"], record);
    assert_same_observation(&replayed["observation"], completed);
    let public_record = game.directory.join("public-record.json");
    fs::write(&public_record, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
    let imported = game.ok(&["replay", "--record", public_record.to_str().unwrap()]);
    assert_eq!(imported["record"], record);
    assert_same_observation(&imported["observation"], completed);
    assert_eq!(game.ok(&["recommend"]), Value::Null);

    let before = fs::read(&game.save).unwrap();
    let stopped = game.ok(&["auto"]);
    assert_eq!(stopped["commands_applied"], 0);
    assert_same_observation(&stopped["observation"], completed);
    assert_eq!(fs::read(&game.save).unwrap(), before);
}

#[test]
fn round_transition_resumes_clears_workers_and_replenishes_spaces() {
    let game = GameFile::new();
    let first_work_end = game.ok(&["auto", "--stop-at-work-end"])["observation"].clone();
    assert_eq!(first_work_end["round"], 1);
    assert_eq!(first_work_end["phase"], "work_phase_complete");
    let forest = space(&first_work_end, "forest");
    let previous_wood = forest["accumulation"]["wood"].as_u64().unwrap_or(0);
    let refill_wood = forest["refill"]["wood"].as_u64().unwrap();
    let mut observation = first_work_end.clone();
    let mut phases = Vec::new();
    for index in 0..80 {
        observation =
            game.ok(&["advance", "--id", &format!("next-round-{index}")])["observation"].clone();
        assert_eq!(game.ok(&["show"]), observation);
        for action in observation["spaces"].as_array().unwrap() {
            for placement in action["occupants"].as_array().unwrap() {
                let placement: WorkerPlacement = serde_json::from_value(placement.clone()).unwrap();
                let player = &observation["players"][placement.player];
                let location = match placement.worker {
                    WorkerRef::Family { index } => &player["workers"][index],
                    WorkerRef::Guest { index } => &player["guest_workers"][index]["space"],
                    WorkerRef::ReedHut => &player["reed_hut_resident"]["space"],
                };
                assert_eq!(
                    location, &action["id"],
                    "a returned worker must no longer occupy an action space"
                );
            }
        }
        phases.push(observation["phase"].as_str().unwrap().to_string());
        if observation["round"] == 2
            && observation["phase"] == "work"
            && observation["lifecycle"].is_null()
        {
            break;
        }
    }
    assert_eq!(observation["round"], 2);
    assert_eq!(observation["phase"], "work");
    for phase in ["return_home", "round_end", "round_start", "replenish"] {
        assert!(phases.iter().any(|seen| seen == phase), "{phases:?}");
    }
    assert!(!phases.iter().any(|phase| phase == "feeding"));
    assert_eq!(
        observation["round_starting_player"],
        first_work_end["starting_player"]
    );
    assert_eq!(
        observation["current_player"],
        observation["round_starting_player"]
    );
    assert!(
        observation["players"]
            .as_array()
            .unwrap()
            .iter()
            .all(|player| {
                player["workers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(Value::is_null)
            })
    );
    assert!(
        observation["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .all(|space| space["occupants"].as_array().unwrap().is_empty())
    );
    assert_eq!(
        space(&observation, "forest")["accumulation"]["wood"],
        previous_wood + refill_wood
    );
    assert_eq!(
        observation["spaces"].as_array().unwrap().len(),
        first_work_end["spaces"].as_array().unwrap().len() + 1
    );
    assert_eq!(game.ok(&["replay"])["observation"], observation);
}

#[test]
fn undoing_raw_conversion_preserves_the_prior_grain_placement_in_the_record() {
    let game = GameFile::new();
    for (player, space) in [
        (0, "grain_seeds"),
        (1, "forest"),
        (2, "clay_pit"),
        (3, "reed_bank"),
        (4, "fishing"),
    ] {
        game.ok(&[
            "place",
            "--player",
            &player.to_string(),
            "--worker",
            "0",
            "--space",
            space,
            "--id",
            &format!("place-{player}"),
        ]);
        finish_resolution(&game, &format!("finish-{player}"));
    }
    let before = game.ok(&["show"]);
    let previous_record = game.ok(&["record"]);
    assert_eq!(before["current_player"], 0);
    assert_eq!(before["players"][0]["inventory"]["grain"], 1);
    game.ok(&[
        "convert-raw",
        "--player",
        "0",
        "--good",
        "grain",
        "--amount",
        "1",
        "--id",
        "raw-grain",
    ]);
    let converted = finish_resolution(&game, "finish-conversion");
    assert_eq!(
        converted["players"][0]["inventory"]["grain"]
            .as_u64()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        converted["players"][0]["inventory"]["food"]
            .as_u64()
            .unwrap(),
        before["players"][0]["inventory"]["food"].as_u64().unwrap() + 1
    );
    let prior_events = before["lifecycle_trace"].as_array().unwrap().len();
    let conversion_events = &converted["lifecycle_trace"].as_array().unwrap()[prior_events..];
    assert_eq!(conversion_events.len(), 3);
    assert!(
        conversion_events
            .iter()
            .all(|event| event["operation"]["target"] == "goods-convert")
    );
    assert_eq!(conversion_events[0]["boundary"], "before");
    assert_eq!(conversion_events[1]["result"]["type"], "conversion");
    assert_eq!(conversion_events[1]["result"]["input"]["grain"], 1);
    assert_eq!(conversion_events[1]["result"]["output"]["food"], 1);
    assert_eq!(conversion_events[2]["boundary"], "after");
    let converted_bytes = fs::read(&game.save).unwrap();
    game.run(
        &["--bot", "undo", "--player", "0", "--id", "bot-undo"],
        false,
    );
    assert_eq!(fs::read(&game.save).unwrap(), converted_bytes);
    game.ok(&["undo", "--player", "0", "--id", "undo-conversion"]);
    let restored = game.ok(&["show"]);
    assert_eq!(restored["players"], before["players"]);
    assert_eq!(restored["spaces"], before["spaces"]);
    assert_eq!(restored["trace"], before["trace"]);
    assert_eq!(restored["lifecycle_trace"], before["lifecycle_trace"]);
    assert_eq!(game.ok(&["record"]), previous_record);
    let replayed = game.ok(&["replay"])["observation"].clone();
    assert_eq!(replayed["players"], restored["players"]);
    assert_eq!(replayed["spaces"], restored["spaces"]);
}
