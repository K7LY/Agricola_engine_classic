use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct GameFile {
    directory: PathBuf,
    save: PathBuf,
}

impl GameFile {
    fn empty() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "agricola-deck-cli-test-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        Self {
            save: directory.join("nested/game.json"),
            directory,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_agricola"))
            .arg("--save")
            .arg(&self.save)
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "stdout={}; stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(response["ok"], true, "{response}");
        response["result"].clone()
    }
}

impl Drop for GameFile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn complete_catalog_has_the_exact_active_card_whitelist_without_touching_a_save() {
    let game = GameFile::empty();
    let defined = game.ok(&["catalog"]);
    assert_eq!(defined.as_array().unwrap().len(), 1013);
    let catalog = defined.as_array().unwrap();
    assert!(catalog.iter().all(|card| card.get("name").is_none()));
    for id in ["101081", "101125", "101132"] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["printed_points"], 0, "{id}");
    }
    let jack = catalog.iter().find(|card| card["id"] == "107003").unwrap();
    assert_eq!(jack["source_id"], "107003");
    assert_eq!(jack["kind"], "occupation");
    assert_eq!(jack["printed_points"], 0);
    assert_eq!(
        jack["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(jack["additional_play_cost"], serde_json::json!({}));
    assert_eq!(jack["prerequisite"], serde_json::json!({"kind":"none"}));
    let golem = catalog.iter().find(|card| card["id"] == "107020").unwrap();
    assert_eq!(golem["source_id"], "107020");
    assert_eq!(golem["kind"], "minor_improvement");
    assert_eq!(golem["printed_points"], 1);
    assert_eq!(
        golem["cost"],
        serde_json::json!({"kind":"resources","goods":{"clay":2}})
    );
    assert_eq!(
        golem["prerequisite"],
        serde_json::json!({"kind":"owned_improvement","one_of":"oven_or_cooking_hearth"})
    );
    let venus = catalog.iter().find(|card| card["id"] == "107021").unwrap();
    assert_eq!(venus["kind"], "minor_improvement");
    assert_eq!(venus["printed_points"], 0);
    assert_eq!(
        venus["cost"],
        serde_json::json!({"kind":"resources","goods":{"clay":2}})
    );
    assert_eq!(venus["prerequisite"], serde_json::json!({"kind":"none"}));
    let bible = catalog.iter().find(|card| card["id"] == "107022").unwrap();
    assert_eq!(bible["source_id"], "107022");
    assert_eq!(bible["kind"], "minor_improvement");
    assert_eq!(bible["printed_points"], 1);
    assert_eq!(
        bible["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":1}})
    );
    assert_eq!(
        bible["prerequisite"],
        serde_json::json!({"kind":"occupations","minimum":1})
    );
    let wall = catalog.iter().find(|card| card["id"] == "107023").unwrap();
    assert_eq!(wall["source_id"], "107023");
    assert_eq!(wall["kind"], "minor_improvement");
    assert_eq!(wall["printed_points"], 0);
    assert_eq!(
        wall["cost"],
        serde_json::json!({"kind":"resources","goods":{"clay":3}})
    );
    assert_eq!(wall["prerequisite"], serde_json::json!({"kind":"none"}));
    let hero = catalog.iter().find(|card| card["id"] == "107005").unwrap();
    assert_eq!(hero["source_id"], "107005");
    assert_eq!(hero["kind"], "occupation");
    assert_eq!(hero["printed_points"], 0);
    assert_eq!(
        hero["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(hero["prerequisite"], serde_json::json!({"kind":"none"}));
    let bureaucrat = catalog.iter().find(|card| card["id"] == "107007").unwrap();
    assert_eq!(bureaucrat["source_id"], "107007");
    assert_eq!(bureaucrat["kind"], "occupation");
    assert_eq!(bureaucrat["printed_points"], 0);
    assert_eq!(
        bureaucrat["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        bureaucrat["prerequisite"],
        serde_json::json!({"kind":"none"})
    );
    let chapel = catalog.iter().find(|card| card["id"] == "107017").unwrap();
    assert_eq!(chapel["source_id"], "107017");
    assert_eq!(chapel["kind"], "minor_improvement");
    assert_eq!(chapel["printed_points"], 1);
    assert_eq!(
        chapel["cost"],
        serde_json::json!({"kind":"resources","goods":{"clay":2}})
    );
    assert_eq!(chapel["prerequisite"], serde_json::json!({"kind":"none"}));
    let nicholas = catalog.iter().find(|card| card["id"] == "107012").unwrap();
    assert_eq!(nicholas["source_id"], "107012");
    assert_eq!(nicholas["kind"], "occupation");
    assert_eq!(nicholas["printed_points"], 0);
    assert_eq!(
        nicholas["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(nicholas["prerequisite"], serde_json::json!({"kind":"none"}));
    let bagpiper = catalog.iter().find(|card| card["id"] == "107008").unwrap();
    assert_eq!(bagpiper["source_id"], "107008");
    assert_eq!(bagpiper["kind"], "occupation");
    assert_eq!(bagpiper["printed_points"], 0);
    assert_eq!(
        bagpiper["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(bagpiper["prerequisite"], serde_json::json!({"kind":"none"}));
    let weekend = catalog.iter().find(|card| card["id"] == "107002").unwrap();
    assert_eq!(weekend["source_id"], "107002");
    assert_eq!(weekend["kind"], "occupation");
    assert_eq!(weekend["printed_points"], 0);
    assert_eq!(
        weekend["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(weekend["prerequisite"], serde_json::json!({"kind":"none"}));
    let governor = catalog.iter().find(|card| card["id"] == "107001").unwrap();
    assert_eq!(governor["source_id"], "107001");
    assert_eq!(governor["kind"], "occupation");
    assert_eq!(governor["printed_points"], 0);
    assert_eq!(
        governor["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(governor["prerequisite"], serde_json::json!({"kind":"none"}));
    let robber = catalog.iter().find(|card| card["id"] == "107011").unwrap();
    assert_eq!(robber["source_id"], "107011");
    assert_eq!(robber["kind"], "occupation");
    assert_eq!(robber["printed_points"], 0);
    assert_eq!(
        robber["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(robber["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(robber["modifiers"], serde_json::json!(["skip_work_turn"]));
    let five_year = catalog.iter().find(|card| card["id"] == "107024").unwrap();
    assert_eq!(five_year["source_id"], "107024");
    assert_eq!(five_year["kind"], "minor_improvement");
    assert_eq!(five_year["printed_points"], 0);
    assert_eq!(
        five_year["cost"],
        serde_json::json!({"kind":"resources","goods":{}})
    );
    assert_eq!(
        five_year["prerequisite"],
        serde_json::json!({"kind":"occupations_and_empty_physical_fields","occupations":2,"fields":1})
    );
    for id in ["107016", "107018"] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["kind"], "minor_improvement");
        assert_eq!(card["printed_points"], 0);
        assert_eq!(
            card["cost"],
            serde_json::json!({"kind":"resources","goods":{}})
        );
    }
    let hops = catalog.iter().find(|card| card["id"] == "107018").unwrap();
    assert_eq!(
        hops["prerequisite"],
        serde_json::json!({"kind":"empty_physical_fields","minimum":1})
    );
    let golden = catalog.iter().find(|card| card["id"] == "107013").unwrap();
    assert_eq!(golden["source_id"], "107013");
    assert_eq!(golden["kind"], "minor_improvement");
    assert_eq!(golden["printed_points"], 0);
    assert_eq!(
        golden["cost"],
        serde_json::json!({"kind":"resources","goods":{"food":1}})
    );
    assert_eq!(golden["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(golden["abilities"], serde_json::json!([]));
    assert_eq!(
        golden["modifiers"],
        serde_json::json!([{"improvement_resource_substitution":{
            "from":["wood","clay","reed","stone"],"to":["wood","clay","reed","stone"]
        }}])
    );
    let teacher = catalog.iter().find(|card| card["id"] == "107004").unwrap();
    assert_eq!(teacher["source_id"], "107004");
    assert_eq!(teacher["kind"], "occupation");
    assert_eq!(teacher["printed_points"], 0);
    assert_eq!(teacher["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(
        teacher["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    let schoolhouse = catalog.iter().find(|card| card["id"] == "107014").unwrap();
    assert_eq!(schoolhouse["source_id"], "107014");
    assert_eq!(schoolhouse["kind"], "minor_improvement");
    assert_eq!(schoolhouse["printed_points"], 1);
    assert_eq!(
        schoolhouse["cost"],
        serde_json::json!({"kind":"resources","goods":{"clay":1,"wood":1}})
    );
    assert_eq!(
        schoolhouse["prerequisite"],
        serde_json::json!({"kind":"none"})
    );
    let seeress = catalog.iter().find(|card| card["id"] == "107006").unwrap();
    assert_eq!(seeress["source_id"], "107006");
    assert_eq!(seeress["kind"], "occupation");
    assert_eq!(seeress["printed_points"], 0);
    assert_eq!(
        seeress["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(seeress["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(
        seeress["modifiers"],
        serde_json::json!(["private_next_round"])
    );
    let snitch = catalog.iter().find(|card| card["id"] == "107010").unwrap();
    assert_eq!(snitch["source_id"], "107010");
    assert_eq!(snitch["kind"], "occupation");
    assert_eq!(snitch["printed_points"], 0);
    assert_eq!(
        snitch["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(snitch["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(snitch["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(snitch["abilities"][0]["execution"], "optional");
    assert_eq!(
        snitch["abilities"][0]["effect"],
        serde_json::json!({"kind":"deactivate_occupation"})
    );
    let wine = catalog.iter().find(|card| card["id"] == "107019").unwrap();
    assert_eq!(wine["source_id"], "107019");
    assert_eq!(wine["kind"], "minor_improvement");
    assert_eq!(wine["printed_points"], 1);
    assert_eq!(
        wine["cost"],
        serde_json::json!({"kind":"resources","goods":{"stone":2}})
    );
    assert_eq!(
        wine["prerequisite"],
        serde_json::json!({"kind":"unfenced_stables","minimum":1})
    );
    assert_eq!(wine["abilities"].as_array().unwrap().len(), 2);
    let only_child = catalog.iter().find(|card| card["id"] == "107009").unwrap();
    assert_eq!(only_child["kind"], "occupation");
    let beer_festival = catalog.iter().find(|card| card["id"] == "107015").unwrap();
    assert_eq!(beer_festival["kind"], "minor_improvement");
    assert_eq!(beer_festival["printed_points"], 0);
    assert_eq!(
        beer_festival["cost"],
        serde_json::json!({"kind":"resources","goods":{"food":1}})
    );
    assert_eq!(
        beer_festival["prerequisite"],
        serde_json::json!({"kind":"family_members","minimum":3})
    );
    let guest = catalog.iter().find(|card| card["id"] == "105017").unwrap();
    assert_eq!(guest["source_id"], "105017");
    assert_eq!(guest["kind"], "minor_improvement");
    assert_eq!(guest["printed_points"], 1);
    assert_eq!(
        guest["cost"],
        serde_json::json!({"kind":"resources","goods":{}})
    );
    assert_eq!(
        guest["prerequisite"],
        serde_json::json!({"kind":"vacant_family_room"})
    );
    assert_eq!(guest["modifiers"], serde_json::json!([]));
    assert_eq!(guest["abilities"], serde_json::json!([]));
    let housing = catalog.iter().find(|card| card["id"] == "105020").unwrap();
    assert_eq!(housing["source_id"], "105020");
    assert_eq!(housing["kind"], "minor_improvement");
    assert_eq!(housing["printed_points"], 0);
    assert_eq!(
        housing["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":1,"reed":1}})
    );
    assert_eq!(
        housing["prerequisite"],
        serde_json::json!({"kind":"built_stables","minimum":1})
    );
    assert_eq!(housing["modifiers"], serde_json::json!([]));
    assert_eq!(housing["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        housing["abilities"][0]["trigger"],
        serde_json::json!({"target":"card-play","boundary":"after"})
    );
    assert_eq!(
        housing["abilities"][0]["selector"],
        serde_json::json!({"kind":"owner_source_play"})
    );
    assert_eq!(housing["abilities"][0]["execution"], "mandatory");
    assert_eq!(
        housing["abilities"][0]["effect"],
        serde_json::json!({"kind":"farm_card_action","action":"convert_stable_to_family_room"})
    );
    let singers = catalog.iter().find(|card| card["id"] == "105009").unwrap();
    assert_eq!(singers["source_id"], "105009");
    assert_eq!(singers["kind"], "occupation");
    assert_eq!(singers["printed_points"], 0);
    assert_eq!(
        singers["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(singers["additional_play_cost"], serde_json::json!({}));
    assert_eq!(singers["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(
        singers["modifiers"],
        serde_json::json!([{"card_worker_placement":{"points":1}}])
    );
    assert_eq!(singers["abilities"], serde_json::json!([]));
    let waltzer = catalog.iter().find(|card| card["id"] == "105010").unwrap();
    assert_eq!(waltzer["source_id"], "105010");
    assert_eq!(waltzer["kind"], "occupation");
    assert_eq!(waltzer["printed_points"], 0);
    assert_eq!(
        waltzer["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(waltzer["additional_play_cost"], serde_json::json!({}));
    assert_eq!(waltzer["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(
        waltzer["modifiers"],
        serde_json::json!(["same_board_person_pair"])
    );
    assert_eq!(waltzer["abilities"], serde_json::json!([]));
    let sleeping = catalog.iter().find(|card| card["id"] == "101139").unwrap();
    assert_eq!(
        sleeping["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":1}})
    );
    assert_eq!(
        sleeping["prerequisite"],
        serde_json::json!({"kind":"grain_fields","minimum":2})
    );
    assert_eq!(sleeping["printed_points"], 1);
    assert_eq!(
        sleeping["modifiers"][1],
        serde_json::json!({"occupied_action_spaces":{
        "spaces":["p5_occupation_or_family_growth"],"minimum_round":5}})
    );
    for (kind, count) in [
        ("occupation", 514),
        ("minor_improvement", 489),
        ("major_improvement", 10),
    ] {
        assert_eq!(
            catalog.iter().filter(|card| card["kind"] == kind).count(),
            count
        );
    }
    let pond = catalog.iter().find(|card| card["id"] == "108046").unwrap();
    assert_eq!(
        pond["modifiers"][0]["end_work_movement"]["rule"]["origin"],
        "fishing"
    );
    assert_eq!(
        pond["modifiers"][0]["end_work_movement"]["rule"]["food_cost"],
        1
    );
    let oak = catalog.iter().find(|card| card["id"] == "105024").unwrap();
    assert_eq!(oak["source_id"], "105024");
    assert_eq!(oak["kind"], "minor_improvement");
    assert_eq!(oak["printed_points"], 0);
    assert_eq!(
        oak["cost"],
        serde_json::json!({"kind":"resources","goods":{}})
    );
    assert_eq!(
        oak["prerequisite"],
        serde_json::json!({"kind":"occupations","minimum":1})
    );
    assert_eq!(oak["abilities"].as_array().unwrap().len(), 2);
    assert_eq!(
        oak["abilities"][0]["trigger"],
        serde_json::json!({"target":"round-start-phase","boundary":"before"})
    );
    assert_eq!(oak["abilities"][0]["execution"], "mandatory");
    assert_eq!(
        oak["abilities"][0]["effect"],
        serde_json::json!({"kind":"return_price_marker"})
    );
    assert_eq!(
        oak["abilities"][1]["trigger"],
        serde_json::json!({"target":"game","boundary":"during"})
    );
    assert_eq!(oak["abilities"][1]["execution"], "optional");
    assert_eq!(
        oak["abilities"][1]["limit"],
        serde_json::json!({"kind":"once_per_source"})
    );
    assert_eq!(
        oak["abilities"][1]["effect"],
        serde_json::json!({"kind":"buy_price_marker_stock"})
    );
    let neutrality = catalog.iter().find(|card| card["id"] == "105016").unwrap();
    assert_eq!(neutrality["source_id"], "105016");
    assert_eq!(neutrality["kind"], "minor_improvement");
    assert_eq!(neutrality["printed_points"], 0);
    assert_eq!(
        neutrality["cost"],
        serde_json::json!({"kind":"resources","goods":{}})
    );
    assert_eq!(
        neutrality["prerequisite"],
        serde_json::json!({"kind":"occupations","minimum":2})
    );
    assert_eq!(neutrality["abilities"], serde_json::json!([]));
    let opinion = catalog.iter().find(|card| card["id"] == "105006").unwrap();
    assert_eq!(opinion["source_id"], "105006");
    assert_eq!(opinion["kind"], "occupation");
    assert_eq!(opinion["printed_points"], 0);
    assert_eq!(
        opinion["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(opinion["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(opinion["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        opinion["abilities"][0]["trigger"],
        serde_json::json!({"target":"round-start-phase","boundary":"end"})
    );
    assert_eq!(opinion["abilities"][0]["execution"], "optional");
    assert_eq!(
        opinion["abilities"][0]["effect"],
        serde_json::json!({"kind":"claim_action_space"})
    );
    let vineyard = catalog.iter().find(|card| card["id"] == "105021").unwrap();
    assert_eq!(vineyard["source_id"], "105021");
    assert_eq!(vineyard["kind"], "minor_improvement");
    assert_eq!(vineyard["printed_points"], 1);
    assert_eq!(
        vineyard["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":1,"stone":1}})
    );
    assert_eq!(vineyard["prerequisite"], serde_json::json!({"kind":"none"}));
    let ball = catalog.iter().find(|card| card["id"] == "105015").unwrap();
    assert_eq!(ball["source_id"], "105015");
    assert_eq!(ball["kind"], "minor_improvement");
    assert_eq!(ball["printed_points"], 1);
    assert_eq!(
        ball["cost"],
        serde_json::json!({"kind":"resources","goods":{}})
    );
    assert_eq!(
        ball["prerequisite"],
        serde_json::json!({"kind":"occupations","minimum":3})
    );
    let education = catalog.iter().find(|card| card["id"] == "105019").unwrap();
    assert_eq!(education["source_id"], "105019");
    assert_eq!(education["kind"], "minor_improvement");
    assert_eq!(education["printed_points"], 0);
    assert_eq!(
        education["cost"],
        serde_json::json!({"kind":"resources","goods":{}})
    );
    assert_eq!(
        education["prerequisite"],
        serde_json::json!({"kind":"occupations","minimum":1})
    );
    assert_eq!(education["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        education["abilities"][0]["trigger"],
        serde_json::json!({"target":"family-growth","boundary":"after"})
    );
    assert_eq!(education["abilities"][0]["execution"], "optional");
    assert_eq!(
        education["abilities"][0]["effect"],
        serde_json::json!({
            "kind":"grant_action", "action":{"kind":"play_card", "occupation_food_cost":1,
                "allow_occupation":true, "allow_minor":false}
        })
    );
    let coffee = catalog.iter().find(|card| card["id"] == "105013").unwrap();
    assert_eq!(coffee["source_id"], "105013");
    assert_eq!(coffee["kind"], "minor_improvement");
    assert_eq!(coffee["printed_points"], 2);
    assert_eq!(
        coffee["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":1,"clay":1,"stone":2}})
    );
    assert_eq!(coffee["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(
        coffee["modifiers"][0]["additional_action_space"]["rule"]["reward"],
        serde_json::json!({"type":"receive_for_user_and_owner","good":"food","amount":1})
    );
    assert_eq!(
        coffee["modifiers"][0]["additional_action_space"]["rule"]["other_player_food_fee"],
        0
    );
    for id in ["105001", "105002"] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["source_id"], id);
        assert_eq!(card["kind"], "occupation");
        assert_eq!(card["printed_points"], 0);
        assert_eq!(
            card["cost"],
            serde_json::json!({"kind":"occupation_action_fee"})
        );
        assert_eq!(card["additional_play_cost"], serde_json::json!({}));
        assert_eq!(card["prerequisite"], serde_json::json!({"kind":"none"}));
        assert_eq!(card["conversions"], serde_json::json!([]));
    }
    let instructor = catalog.iter().find(|card| card["id"] == "105004").unwrap();
    assert_eq!(instructor["source_id"], "105004");
    assert_eq!(instructor["kind"], "occupation");
    assert_eq!(instructor["printed_points"], 0);
    assert_eq!(
        instructor["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        instructor["prerequisite"],
        serde_json::json!({"kind":"none"})
    );
    assert_eq!(instructor["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        instructor["abilities"][0]["trigger"],
        serde_json::json!({"target":"family-growth","boundary":"after"})
    );
    assert_eq!(instructor["abilities"][0]["execution"], "mandatory");
    assert_eq!(
        instructor["abilities"][0]["selector"],
        serde_json::json!({"kind":"other_player"})
    );
    assert_eq!(
        instructor["abilities"][0]["effect"],
        serde_json::json!({"kind":"collect_growth_food"})
    );
    let backer = catalog.iter().find(|card| card["id"] == "105001").unwrap();
    assert_eq!(backer["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        backer["abilities"][0]["trigger"],
        serde_json::json!({"target":"goods-receive","boundary":"after"})
    );
    assert_eq!(
        backer["abilities"][0]["selector"],
        serde_json::json!({"kind":"other_player"})
    );
    assert_eq!(backer["abilities"][0]["execution"], "optional");
    assert_eq!(
        backer["abilities"][0]["effect"],
        serde_json::json!({"kind":"buy_received_animal"})
    );
    let artist = catalog.iter().find(|card| card["id"] == "105002").unwrap();
    let abilities = artist["abilities"].as_array().unwrap();
    assert_eq!(abilities.len(), 6);
    for (index, animal) in ["sheep", "boar", "cattle"].iter().enumerate() {
        for (offset, selector) in [
            serde_json::json!({"kind":"owner_action_space","space":"traveling_players"}),
            serde_json::json!({"kind":"owner_action_branch","space":"p5_build_room_or_traveling_players","branch":"traveling_players"}),
        ].into_iter().enumerate() {
            let ability = &abilities[index * 2 + offset];
            assert_eq!(ability["trigger"], serde_json::json!({"target":"action-use","boundary":"after"}));
            assert_eq!(ability["selector"], selector);
            assert_eq!(ability["execution"], "optional");
            assert_eq!(ability["limit"], serde_json::json!({"kind":"once_per_work_turn"}));
            assert_eq!(ability["effect"], serde_json::json!({"kind":"convert","bonus_points":0,"input":{(*animal):1},"output":{"food":4}}));
        }
    }
    for (id, occupations, goods) in [
        ("105018", 2, serde_json::json!({"stone":1})),
        ("105023", 3, serde_json::json!({})),
    ] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["source_id"], id);
        assert_eq!(card["kind"], "minor_improvement");
        assert_eq!(card["printed_points"], 0);
        assert_eq!(
            card["cost"],
            serde_json::json!({"kind":"resources","goods":goods})
        );
        assert_eq!(
            card["prerequisite"],
            serde_json::json!({"kind":"occupations","minimum":occupations})
        );
        assert_eq!(card["abilities"].as_array().unwrap().len(), 1);
        assert_eq!(
            card["abilities"][0]["trigger"],
            serde_json::json!({"target":"goods-convert","boundary":"after"})
        );
        assert_eq!(card["abilities"][0]["execution"], "mandatory");
    }
    let mallet = catalog.iter().find(|card| card["id"] == "105018").unwrap();
    assert_eq!(
        mallet["abilities"][0]["selector"],
        serde_json::json!({"kind":"owner_conversion_by_pan_icon_improvement"})
    );
    assert_eq!(
        mallet["abilities"][0]["effect"],
        serde_json::json!({"kind":"reward_conversion_input","good":"cattle","food_per_input":1,"points_per_input":1})
    );
    let lederhosen = catalog.iter().find(|card| card["id"] == "105023").unwrap();
    assert_eq!(
        lederhosen["abilities"][0]["selector"],
        serde_json::json!({"kind":"owner_animal_to_food_conversion"})
    );
    assert_eq!(
        lederhosen["abilities"][0]["effect"],
        serde_json::json!({"kind":"store_sheep_conversion_food"})
    );
    assert_eq!(
        lederhosen["modifiers"],
        serde_json::json!([{"end_score":{"rule":{"kind":"stored_food_family_bonus"}}}])
    );
    let spielefest = catalog.iter().find(|card| card["id"] == "105014").unwrap();
    assert_eq!(spielefest["kind"], "minor_improvement");
    assert_eq!(spielefest["printed_points"], 2);
    assert_eq!(
        spielefest["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":2,"food":3}})
    );
    assert_eq!(
        spielefest["prerequisite"],
        serde_json::json!({"kind":"occupations","minimum":3})
    );
    assert_eq!(
        spielefest["modifiers"][0]["additional_action_space"]["rule"]["reward"],
        serde_json::json!({"type":"bonus_points","points":2})
    );
    assert_eq!(
        spielefest["modifiers"][0]["additional_action_space"]["rule"]["other_player_food_fee"],
        1
    );
    let vagabond = catalog.iter().find(|card| card["id"] == "105005").unwrap();
    assert_eq!(vagabond["kind"], "occupation");
    assert_eq!(vagabond["printed_points"], 0);
    assert_eq!(
        vagabond["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(vagabond["additional_play_cost"], serde_json::json!({}));
    assert_eq!(vagabond["prerequisite"], serde_json::json!({"kind":"none"}));
    let environmentalist = catalog.iter().find(|card| card["id"] == "105008").unwrap();
    assert_eq!(environmentalist["source_id"], "105008");
    assert_eq!(environmentalist["kind"], "occupation");
    assert_eq!(environmentalist["printed_points"], 0);
    assert_eq!(
        environmentalist["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        environmentalist["additional_play_cost"],
        serde_json::json!({})
    );
    assert_eq!(
        environmentalist["prerequisite"],
        serde_json::json!({"kind":"none"})
    );
    assert_eq!(environmentalist["abilities"], serde_json::json!([]));
    assert_eq!(
        environmentalist["modifiers"],
        serde_json::json!([{"improvement_resource_substitution":{
            "from":["clay","reed","stone"],"to":["wood"]
        }}])
    );
    let prodigy = catalog.iter().find(|card| card["id"] == "105012").unwrap();
    assert_eq!(prodigy["source_id"], "105012");
    assert_eq!(prodigy["kind"], "occupation");
    assert_eq!(prodigy["printed_points"], 0);
    assert_eq!(
        prodigy["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(prodigy["additional_play_cost"], serde_json::json!({}));
    assert_eq!(prodigy["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(prodigy["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        prodigy["abilities"][0]["selector"],
        serde_json::json!({"kind":"owner"})
    );
    assert_eq!(
        prodigy["abilities"][0]["trigger"],
        serde_json::json!({"target":"family-growth","boundary":"after"})
    );
    assert_eq!(prodigy["abilities"][0]["execution"], "optional");
    assert_eq!(
        prodigy["abilities"][0]["effect"],
        serde_json::json!({"kind":"pay_for_points","good":"wood","cost_per_point":1,"maximum":2})
    );
    let mail = catalog.iter().find(|card| card["id"] == "103329").unwrap();
    assert_eq!(mail["kind"], "occupation");
    assert_eq!(mail["printed_points"], 0);
    assert_eq!(
        mail["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        mail["modifiers"],
        serde_json::json!(["delay_other_action_goods"])
    );
    let dance = catalog.iter().find(|card| card["id"] == "103334").unwrap();
    assert_eq!(dance["kind"], "occupation");
    assert_eq!(dance["printed_points"], 0);
    assert_eq!(
        dance["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        dance["self_before_payment_receipt"],
        serde_json::json!({"food":4})
    );
    assert_eq!(dance["play_disposition"], "return_own_hand");
    let sower = catalog.iter().find(|card| card["id"] == "103331").unwrap();
    assert_eq!(sower["kind"], "occupation");
    assert_eq!(sower["printed_points"], 0);
    let herald = catalog.iter().find(|card| card["id"] == "103327").unwrap();
    assert_eq!(herald["kind"], "occupation");
    assert_eq!(herald["printed_points"], 0);
    assert_eq!(
        herald["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        herald["modifiers"],
        serde_json::json!(["private_round_order"])
    );
    let businessman = catalog.iter().find(|card| card["id"] == "101228").unwrap();
    assert_eq!(businessman["kind"], "occupation");
    assert_eq!(
        businessman["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    let net_fisherman = catalog.iter().find(|card| card["id"] == "101248").unwrap();
    assert_eq!(net_fisherman["kind"], "occupation");
    assert_eq!(net_fisherman["printed_points"], 0);
    assert_eq!(
        net_fisherman["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    let deliveryman = catalog.iter().find(|card| card["id"] == "101265").unwrap();
    assert_eq!(deliveryman["kind"], "occupation");
    assert_eq!(deliveryman["printed_points"], 0);
    assert_eq!(
        deliveryman["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    let water_mill = catalog.iter().find(|card| card["id"] == "101103").unwrap();
    assert_eq!(water_mill["kind"], "minor_improvement");
    assert_eq!(water_mill["printed_points"], 2);
    assert_eq!(
        water_mill["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":1,"clay":2,"reed":1,"stone":2}})
    );
    for (id, occupations, uses) in [("101115", 3, 2), ("101119", 1, 1)] {
        let plough = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(plough["kind"], "minor_improvement");
        assert_eq!(
            plough["cost"],
            serde_json::json!({"kind":"resources","goods":{"wood":3}})
        );
        assert_eq!(
            plough["prerequisite"],
            serde_json::json!({"kind":"occupations","minimum":occupations})
        );
        assert_eq!(
            plough["modifiers"],
            serde_json::json!([{"plow_upgrade":{"rule":{
                "maximum_fields":3,
                "maximum_uses":uses,
                "allowed_spaces":"plow_field",
                "other_player_food_fee":null
            }}}])
        );
    }
    let layabout = catalog.iter().find(|card| card["id"] == "101244").unwrap();
    assert_eq!(layabout["kind"], "occupation");
    assert_eq!(layabout["printed_points"], 0);
    assert_eq!(
        layabout["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    let fence_placer = catalog.iter().find(|card| card["id"] == "101263").unwrap();
    assert_eq!(fence_placer["kind"], "occupation");
    assert_eq!(fence_placer["printed_points"], 0);
    assert_eq!(
        fence_placer["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        fence_placer["prerequisite"],
        serde_json::json!({"kind":"none"})
    );
    for (id, wood, occupations) in [("101078", 2, 1), ("101080", 1, 3)] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["source_id"], id);
        assert_eq!(card["kind"], "minor_improvement");
        assert_eq!(card["printed_points"], 1);
        assert_eq!(
            card["cost"],
            serde_json::json!({"kind":"resources","goods":{"wood":wood}})
        );
        assert_eq!(
            card["prerequisite"],
            serde_json::json!({"kind":"occupations","minimum":occupations})
        );
    }
    let copse = catalog.iter().find(|card| card["id"] == "101078").unwrap();
    assert_eq!(
        copse["modifiers"],
        serde_json::json!([{"card_crop_field":{"crop":"wood","slots":2}}])
    );
    let spinney = catalog.iter().find(|card| card["id"] == "101080").unwrap();
    assert_eq!(
        spinney["abilities"][0]["selector"],
        serde_json::json!({"kind":"other_player_action_space","space":"forest"})
    );
    assert_eq!(
        spinney["abilities"][0]["trigger"],
        serde_json::json!({"target":"action-use","boundary":"before"})
    );
    for (id, good, first, compensation) in [
        ("101234", "wood", false, 0),
        ("101251", "reed", true, 1),
        ("101255", "stone", true, 1),
    ] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["source_id"], id);
        assert_eq!(card["kind"], "occupation");
        assert_eq!(card["printed_points"], 0);
        assert_eq!(
            card["cost"],
            serde_json::json!({"kind":"occupation_action_fee"})
        );
        assert_eq!(card["prerequisite"], serde_json::json!({"kind":"none"}));
        assert_eq!(
            card["abilities"][0]["selector"],
            serde_json::json!({"kind":"other_player"})
        );
        assert_eq!(
            card["abilities"][0]["trigger"],
            serde_json::json!({"target":"goods-receive","boundary":"before"})
        );
        assert_eq!(
            card["abilities"][0]["effect"],
            serde_json::json!({
                "kind":"buy_action_good", "terms":{"good":good,"first_in_round":first,"supply_food":compensation}
            })
        );
    }
    let lasso = catalog.iter().find(|card| card["id"] == "101088").unwrap();
    assert_eq!(lasso["source_id"], "101088");
    assert_eq!(lasso["kind"], "minor_improvement");
    assert_eq!(lasso["printed_points"], 0);
    assert_eq!(
        lasso["cost"],
        serde_json::json!({"kind":"resources","goods":{"reed":1}})
    );
    assert_eq!(lasso["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(lasso["abilities"], serde_json::json!([]));
    assert_eq!(
        lasso["modifiers"],
        serde_json::json!([{"person_placement_pair":{"required_spaces":["sheep","wild_boar","cattle"]}}])
    );
    let sycophant = catalog.iter().find(|card| card["id"] == "101229").unwrap();
    assert_eq!(sycophant["source_id"], "101229");
    assert_eq!(sycophant["kind"], "occupation");
    assert_eq!(sycophant["printed_points"], 0);
    assert_eq!(
        sycophant["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        sycophant["prerequisite"],
        serde_json::json!({"kind":"none"})
    );
    assert_eq!(
        sycophant["modifiers"],
        serde_json::json!([{"action_space_food_fee":{"space":"grain_seeds","amount":1}}])
    );
    assert_eq!(sycophant["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        sycophant["abilities"][0]["selector"],
        serde_json::json!({"kind":"any_player_action_space","space":"grain_seeds"})
    );
    assert_eq!(
        sycophant["abilities"][0]["trigger"],
        serde_json::json!({"target":"action-use","boundary":"after"})
    );
    assert_eq!(sycophant["abilities"][0]["execution"], "mandatory");
    assert_eq!(
        sycophant["abilities"][0]["effect"],
        serde_json::json!({"kind":"receive","gains":[{"good":"food","quantity":{"kind":"fixed","amount":1}}]})
    );
    let taster = catalog.iter().find(|card| card["id"] == "101260").unwrap();
    assert_eq!(taster["source_id"], "101260");
    assert_eq!(taster["kind"], "occupation");
    assert_eq!(taster["printed_points"], 0);
    assert_eq!(
        taster["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(taster["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(taster["modifiers"], serde_json::json!([]));
    assert_eq!(taster["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        taster["abilities"][0]["selector"],
        serde_json::json!({"kind":"owner"})
    );
    assert_eq!(
        taster["abilities"][0]["trigger"],
        serde_json::json!({"target":"round","boundary":"start"})
    );
    assert_eq!(taster["abilities"][0]["execution"], "optional");
    assert_eq!(
        taster["abilities"][0]["effect"],
        serde_json::json!({"kind":"take_first_work_turn","fee":1})
    );
    let corn_profiteer = catalog.iter().find(|card| card["id"] == "101239").unwrap();
    assert_eq!(corn_profiteer["source_id"], "101239");
    assert_eq!(corn_profiteer["kind"], "occupation");
    assert_eq!(corn_profiteer["printed_points"], 0);
    assert_eq!(
        corn_profiteer["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        corn_profiteer["prerequisite"],
        serde_json::json!({"kind":"none"})
    );
    assert_eq!(corn_profiteer["modifiers"], serde_json::json!([]));
    assert_eq!(corn_profiteer["conversions"], serde_json::json!([]));
    assert_eq!(corn_profiteer["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        corn_profiteer["abilities"][0]["selector"],
        serde_json::json!({"kind":"owner"})
    );
    assert_eq!(
        corn_profiteer["abilities"][0]["trigger"],
        serde_json::json!({"target":"game","boundary":"during"})
    );
    assert_eq!(corn_profiteer["abilities"][0]["execution"], "optional");
    assert_eq!(
        corn_profiteer["abilities"][0]["effect"],
        serde_json::json!({"kind":"offer_grain_sale"})
    );
    for (id, extra_food) in [("101267", 0), ("101291", 4)] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["kind"], "occupation");
        assert_eq!(card["printed_points"], 0);
        assert_eq!(
            card["additional_play_cost"]
                .get("food")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            extra_food
        );
    }
    let fieldsman = catalog.iter().find(|card| card["id"] == "101219").unwrap();
    assert_eq!(fieldsman["kind"], "occupation");
    assert_eq!(fieldsman["printed_points"], 0);
    assert_eq!(
        fieldsman["cost"],
        serde_json::json!({"kind": "occupation_action_fee"})
    );
    let planter = catalog.iter().find(|card| card["id"] == "101090").unwrap();
    assert_eq!(planter["kind"], "minor_improvement");
    assert_eq!(planter["printed_points"], 0);
    assert_eq!(
        planter["cost"],
        serde_json::json!({"kind": "resources", "goods": {}})
    );
    assert_eq!(
        planter["prerequisite"],
        serde_json::json!({"kind": "occupations", "minimum": 2})
    );
    let crock = catalog.iter().find(|card| card["id"] == "101019").unwrap();
    assert_eq!(crock["printed_points"], 1);
    assert_eq!(
        crock["cost"],
        serde_json::json!({"kind":"resources","goods":{"clay":2}})
    );
    assert_eq!(
        crock["abilities"][0]["effect"]["gains"][0]["quantity"]["kind"],
        "by_conversion_input_pairs"
    );
    let trowel = catalog.iter().find(|card| card["id"] == "101050").unwrap();
    assert_eq!(trowel["kind"], "minor_improvement");
    assert_eq!(trowel["printed_points"], 0);
    assert_eq!(
        trowel["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":1}})
    );
    assert_eq!(
        trowel["abilities"][0]["trigger"],
        serde_json::json!({"target":"game","boundary":"during"})
    );
    let desk = catalog.iter().find(|card| card["id"] == "101049").unwrap();
    assert_eq!(
        desk["cost"],
        serde_json::json!({"kind": "resources", "goods": {"wood": 1}})
    );
    assert_eq!(
        desk["prerequisite"],
        serde_json::json!({"kind": "occupations", "minimum": 2})
    );
    assert_eq!(desk["printed_points"], 1);
    let merchant = catalog.iter().find(|card| card["id"] == "101179").unwrap();
    assert_eq!(
        merchant["cost"],
        serde_json::json!({"kind": "occupation_action_fee"})
    );
    assert_eq!(merchant["printed_points"], 0);
    assert!(
        merchant["unresolved_clauses"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    for (id, occupations, points, modifier) in [
        (
            "101018",
            2,
            1,
            serde_json::json!({"card_crop_field":{"crop":"vegetable","slots":1}}),
        ),
        (
            "101047",
            3,
            1,
            serde_json::json!({"card_crop_field":{"crop":"vegetable","slots":1}}),
        ),
        (
            "101032",
            0,
            0,
            serde_json::json!({"extra_vegetable_on_sow":{"amount":1}}),
        ),
    ] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["kind"], "minor_improvement");
        assert_eq!(card["printed_points"], points);
        assert_eq!(card["modifiers"][0], modifier);
        assert_eq!(
            card["prerequisite"],
            if occupations == 0 {
                serde_json::json!({"kind":"none"})
            } else {
                serde_json::json!({"kind":"occupations","minimum":occupations})
            }
        );
        assert_eq!(
            card["cost"]["goods"],
            if id == "101032" {
                serde_json::json!({"wood":1})
            } else {
                serde_json::json!({})
            }
        );
        assert!(card["conversions"].as_array().unwrap().is_empty());
    }
    for (id, kind, cost, modifier) in [
        (
            "101216",
            "occupation",
            serde_json::json!({"kind":"occupation_action_fee"}),
            serde_json::json!("mixed_pastures"),
        ),
        (
            "101208",
            "occupation",
            serde_json::json!({"kind":"occupation_action_fee"}),
            serde_json::json!({"one_unfenced_stable":{"capacity":3}}),
        ),
        (
            "101029",
            "minor_improvement",
            serde_json::json!({"kind":"resources","goods":{}}),
            serde_json::json!({"animal_capacity":{"animal":"sheep","pasture_bonus":2,"unfenced_stable_capacity":2}}),
        ),
        (
            "101203",
            "occupation",
            serde_json::json!({"kind":"occupation_action_fee"}),
            serde_json::json!({"breeding_yield":{"animal":"sheep","minimum_parents":4,"offspring":2}}),
        ),
    ] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["kind"], kind);
        assert_eq!(card["cost"], cost);
        assert_eq!(card["printed_points"], 0);
        assert_eq!(card["modifiers"], serde_json::json!([modifier]));
        assert_eq!(card["abilities"], serde_json::json!([]));
    }
    for id in ["101160", "101193", "101151", "101180", "101191", "101210"] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["kind"], "occupation");
        assert_eq!(card["printed_points"], 0);
        assert_eq!(
            card["cost"],
            serde_json::json!({"kind": "occupation_action_fee"})
        );
    }
    for (id, cost) in [
        ("101011", serde_json::json!({"food": 1})),
        ("101040", serde_json::json!({"food": 2})),
        ("101052", serde_json::json!({"wood": 1})),
        ("101055", serde_json::json!({"stone": 3, "reed": 1})),
    ] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["kind"], "minor_improvement");
        assert_eq!(card["play_disposition"], "pass_left");
        assert_eq!(
            card["cost"],
            serde_json::json!({"kind": "resources", "goods": cost})
        );
        assert_eq!(card["printed_points"], 0);
        assert_eq!(card["abilities"], serde_json::json!([]));
    }
    for (id, kind, cost) in [
        (
            "101013",
            "minor_improvement",
            serde_json::json!({"kind":"resources","goods":{"wood":1,"stone":1}}),
        ),
        (
            "101037",
            "minor_improvement",
            serde_json::json!({"kind":"resources","goods":{"wood":2}}),
        ),
        (
            "101218",
            "occupation",
            serde_json::json!({"kind":"occupation_action_fee"}),
        ),
    ] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["kind"], kind);
        assert_eq!(card["cost"], cost);
        assert_eq!(card["printed_points"], 0);
        assert_eq!(card["modifiers"].as_array().unwrap().len(), 1);
        assert!(card["modifiers"][0]["room_base_cost"].is_object());
    }
    for (id, reductions) in [("101157", 3), ("101199", 2), ("101211", 3)] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["kind"], "occupation");
        assert_eq!(card["printed_points"], 0);
        assert_eq!(
            card["cost"],
            serde_json::json!({"kind": "occupation_action_fee"})
        );
        assert_eq!(card["abilities"], serde_json::json!([]));
        let modifiers = card["modifiers"].as_array().unwrap();
        assert_eq!(modifiers.len(), reductions);
        assert!(
            modifiers
                .iter()
                .all(|modifier| modifier["cost_reduction"].is_object())
        );
    }
    for (id, kind, boundary) in [
        ("101034", "minor_improvement", "before"),
        ("101196", "occupation", "before"),
        ("101169", "occupation", "before"),
        ("101212", "occupation", "after"),
    ] {
        let card = catalog.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["kind"], kind);
        assert_eq!(card["printed_points"], 0);
        assert_eq!(card["play_disposition"], "keep");
        assert_eq!(card["prerequisite"], serde_json::json!({"kind":"none"}));
        assert_eq!(
            card["abilities"][0]["trigger"],
            serde_json::json!({"target":"goods-take", "boundary":boundary})
        );
        assert_eq!(
            card["cost"],
            if id == "101034" {
                serde_json::json!({"kind":"resources", "goods":{"reed":1}})
            } else {
                serde_json::json!({"kind":"occupation_action_fee"})
            }
        );
    }
    let cook = catalog.iter().find(|card| card["id"] == "101181").unwrap();
    assert_eq!(cook["kind"], "occupation");
    assert_eq!(cook["printed_points"], 0);
    assert_eq!(
        cook["modifiers"],
        serde_json::json!(["feed_all_but_two_at_one"])
    );
    let outhouse = catalog.iter().find(|card| card["id"] == "101044").unwrap();
    assert_eq!(outhouse["kind"], "minor_improvement");
    assert_eq!(outhouse["printed_points"], 2);
    assert_eq!(
        outhouse["cost"],
        serde_json::json!({"kind": "resources", "goods": {"wood": 1, "clay": 1}})
    );
    assert_eq!(
        outhouse["prerequisite"],
        serde_json::json!({"kind": "other_player_occupations_below", "maximum_exclusive": 2})
    );
    assert_eq!(outhouse["play_disposition"], "keep");
    assert_eq!(outhouse["abilities"], serde_json::json!([]));
    let bust = catalog.iter().find(|card| card["id"] == "103316").unwrap();
    assert_eq!(bust["kind"], "minor_improvement");
    assert_eq!(bust["printed_points"], 2);
    assert_eq!(
        bust["cost"],
        serde_json::json!({"kind": "resources", "goods": {"stone": 1}})
    );
    assert_eq!(bust["prerequisite"], outhouse["prerequisite"]);
    assert_eq!(bust["play_disposition"], "keep");
    assert_eq!(bust["abilities"], serde_json::json!([]));
    let wood_carver = catalog.iter().find(|card| card["id"] == "101301").unwrap();
    assert_eq!(wood_carver["kind"], "occupation");
    assert_eq!(wood_carver["cost"]["kind"], "occupation_action_fee");
    let seller = catalog.iter().find(|card| card["id"] == "101310").unwrap();
    assert_eq!(seller["kind"], "occupation");
    assert_eq!(seller["printed_points"], 0);
    assert_eq!(seller["cost"]["kind"], "occupation_action_fee");
    assert_eq!(
        seller["abilities"][0]["trigger"],
        serde_json::json!({"target":"goods-receive","boundary":"after"})
    );
    let overseer = catalog.iter().find(|card| card["id"] == "101312").unwrap();
    assert_eq!(overseer["kind"], "occupation");
    assert_eq!(overseer["printed_points"], 0);
    assert_eq!(overseer["cost"]["kind"], "occupation_action_fee");
    let keg = catalog.iter().find(|card| card["id"] == "103314").unwrap();
    assert_eq!(keg["kind"], "minor_improvement");
    assert_eq!(
        keg["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":1}})
    );
    assert_eq!(keg["play_disposition"], "pass_left");
    let gentleman = catalog.iter().find(|card| card["id"] == "103326").unwrap();
    assert_eq!(gentleman["kind"], "occupation");
    assert_eq!(gentleman["cost"]["kind"], "occupation_action_fee");
    assert!(catalog.iter().any(|card| card["id"] == "101302"));
    let gardening_tools = catalog.iter().find(|card| card["id"] == "108076").unwrap();
    assert_eq!(
        gardening_tools["abilities"][0]["effect"]["action"]["kind"],
        "after_paying_supply"
    );
    for id in [
        "105009", "105010", "105024", "105011", "108003", "108021", "110052", "108004", "111070",
        "111078", "112031", "105022", "112002", "115003", "115038", "101111", "101150", "108005",
        "101207", "110100", "110111", "108069", "110015", "110029", "111009", "112036", "112131",
        "108024", "111076", "101093", "101340", "112058",
    ] {
        assert!(
            defined
                .as_array()
                .unwrap()
                .iter()
                .any(|card| card["id"] == id)
        );
    }
    let market_stall = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101039")
        .unwrap();
    assert_eq!(market_stall["play_disposition"], "pass_left");
    assert_eq!(
        market_stall["cost"],
        serde_json::json!({"kind":"resources", "goods":{"grain":1}})
    );
    assert_eq!(market_stall["abilities"], serde_json::json!([]));
    let conjurer = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101167")
        .unwrap();
    assert_eq!(
        conjurer["abilities"][0]["selector"],
        serde_json::json!({
            "kind": "owner_action_branch",
            "space": "p5_build_room_or_traveling_players",
            "branch": "traveling_players"
        })
    );
    let street_musician = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101257")
        .unwrap();
    assert_eq!(
        street_musician["abilities"][0]["selector"],
        serde_json::json!({
            "kind": "other_player_action_branch",
            "space": "p5_build_room_or_traveling_players",
            "branch": "traveling_players"
        })
    );
    let field_worker = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101224")
        .unwrap();
    assert_eq!(
        field_worker["abilities"][0]["trigger"],
        serde_json::json!({"target":"crop-sow", "boundary":"after"})
    );
    assert_eq!(
        field_worker["abilities"][0]["selector"],
        serde_json::json!({"kind":"other_player"})
    );
    assert_eq!(
        field_worker["abilities"][0]["effect"]["gains"][0],
        serde_json::json!({
            "good":"food",
            "quantity":{"kind":"fixed", "amount":1}
        })
    );
    let fence_builder = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101264")
        .unwrap();
    assert_eq!(
        fence_builder["abilities"][0]["trigger"],
        serde_json::json!({"target":"fence-build", "boundary":"after"})
    );
    assert_eq!(
        fence_builder["abilities"][0]["selector"],
        serde_json::json!({"kind":"other_player"})
    );
    assert_eq!(
        fence_builder["abilities"][0]["condition"],
        serde_json::json!({"kind":"actual_fences_built_at_least", "amount":1})
    );
    assert_eq!(
        fence_builder["abilities"][0]["effect"]["gains"][0],
        serde_json::json!({
            "good":"wood",
            "quantity":{
                "kind":"by_fence_count",
                "from":5,
                "fewer":1,
                "at_least":2
            }
        })
    );
    let stockman = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101213")
        .unwrap();
    assert_eq!(stockman["abilities"].as_array().unwrap().len(), 3);
    for (index, (count, good)) in [(2, "cattle"), (3, "boar"), (4, "sheep")]
        .into_iter()
        .enumerate()
    {
        let ability = &stockman["abilities"][index];
        assert_eq!(
            ability["trigger"],
            serde_json::json!({"target":"stable-build", "boundary":"after"})
        );
        assert_eq!(ability["selector"], serde_json::json!({"kind":"owner"}));
        assert_eq!(
            ability["condition"],
            serde_json::json!({"kind":"stable_count_crossed", "count":count})
        );
        assert_eq!(ability["effect"]["gains"][0]["good"], good);
        assert_eq!(
            ability["effect"]["gains"][0]["quantity"],
            serde_json::json!({"kind":"fixed", "amount":1})
        );
    }
    let midwife = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101232")
        .unwrap();
    assert_eq!(
        midwife["abilities"][0]["trigger"],
        serde_json::json!({"target":"family-growth", "boundary":"after"})
    );
    assert_eq!(
        midwife["abilities"][0]["selector"],
        serde_json::json!({"kind":"other_player"})
    );
    assert_eq!(
        midwife["abilities"][0]["condition"],
        serde_json::json!({"kind":"actor_family_exceeds_owner"})
    );
    assert_eq!(
        midwife["abilities"][0]["effect"]["gains"][0],
        serde_json::json!({
            "good":"food",
            "quantity":{
                "kind":"by_family_difference",
                "from":2,
                "smaller":1,
                "at_least":2
            }
        })
    );
    let market_crier = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101245")
        .unwrap();
    assert_eq!(
        market_crier["abilities"][0]["trigger"],
        serde_json::json!({"target":"action-use", "boundary":"after"})
    );
    assert_eq!(
        market_crier["abilities"][0]["selector"],
        serde_json::json!({"kind":"owner_action_space", "space":"grain_seeds"})
    );
    assert_eq!(
        market_crier["abilities"][0]["execution"],
        serde_json::json!("optional")
    );
    assert_eq!(
        market_crier["abilities"][0]["effect"],
        serde_json::json!({
            "kind":"receive_owner_and_others",
            "owner_gains":[
                {"good":"grain", "quantity":{"kind":"fixed", "amount":1}},
                {"good":"vegetable", "quantity":{"kind":"fixed", "amount":1}}
            ],
            "other_gains":[
                {"good":"grain", "quantity":{"kind":"fixed", "amount":1}}
            ]
        })
    );
    let flagon = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101087")
        .unwrap();
    assert_eq!(
        flagon["cost"],
        serde_json::json!({"kind":"resources", "goods":{"clay":1}})
    );
    assert_eq!(
        flagon["abilities"][0]["trigger"],
        serde_json::json!({"target":"card-play", "boundary":"after"})
    );
    assert_eq!(
        flagon["abilities"][0]["selector"],
        serde_json::json!({
            "kind":"any_player_card_play",
            "cards":["101010", "101066"]
        })
    );
    assert_eq!(
        flagon["abilities"][0]["effect"],
        serde_json::json!({
            "kind":"receive_owner_and_others",
            "owner_gains":[
                {"good":"food", "quantity":{"kind":"fixed", "amount":4}}
            ],
            "other_gains":[
                {"good":"food", "quantity":{"kind":"fixed", "amount":1}}
            ]
        })
    );
    let guildmaster = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101341")
        .unwrap();
    assert_eq!(guildmaster["kind"], "occupation");
    assert_eq!(guildmaster["abilities"].as_array().unwrap().len(), 3);
    for (index, (cards, good, amount)) in [
        (vec!["101007", "101258"], "wood", 4),
        (vec!["101008", "101214"], "clay", 4),
        (vec!["101009", "101183"], "reed", 3),
    ]
    .into_iter()
    .enumerate()
    {
        let ability = &guildmaster["abilities"][index];
        assert_eq!(
            ability["trigger"],
            serde_json::json!({"target":"card-play", "boundary":"after"})
        );
        assert_eq!(
            ability["selector"],
            serde_json::json!({"kind":"owner_card_play", "cards":cards})
        );
        assert_eq!(ability["execution"], "mandatory");
        assert_eq!(ability["effect"]["gains"][0]["good"], good);
        assert_eq!(
            ability["effect"]["gains"][0]["quantity"],
            serde_json::json!({"kind":"fixed", "amount":amount})
        );
    }
    let sawmill = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101122")
        .unwrap();
    assert_eq!(sawmill["printed_points"], 3);
    assert_eq!(
        sawmill["prerequisite"],
        serde_json::json!({"kind":"return_owned_improvement", "one_of":"joinery"})
    );
    assert_eq!(
        sawmill["conversions"][0]["input_per_unit"],
        serde_json::json!({"wood":1})
    );
    assert_eq!(
        sawmill["conversions"][0]["output_per_unit"],
        serde_json::json!({"food":3})
    );
    assert_eq!(
        sawmill["conversions"][0]["trigger"],
        serde_json::json!({"target":"harvest", "boundary":"during"})
    );
    let cooking_corner = defined
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101085")
        .unwrap();
    assert_eq!(cooking_corner["printed_points"], 3);
    assert_eq!(
        cooking_corner["prerequisite"],
        serde_json::json!({
            "kind":"return_owned_improvement",
            "one_of":"cooking_hearth"
        })
    );
    assert_eq!(
        cooking_corner["conversions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|recipe| (
                recipe["input_per_unit"].clone(),
                recipe["output_per_unit"].clone(),
                recipe["trigger"]["target"].as_str().unwrap(),
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                serde_json::json!({"vegetable":1}),
                serde_json::json!({"food":4}),
                "game"
            ),
            (
                serde_json::json!({"sheep":1}),
                serde_json::json!({"food":2}),
                "game"
            ),
            (
                serde_json::json!({"boar":1}),
                serde_json::json!({"food":3}),
                "game"
            ),
            (
                serde_json::json!({"cattle":1}),
                serde_json::json!({"food":4}),
                "game"
            ),
            (
                serde_json::json!({"grain":1}),
                serde_json::json!({"food":3}),
                "bread-bake"
            ),
        ]
    );
    for (id, food) in [("101112", 3), ("101192", 2)] {
        let card = defined
            .as_array()
            .unwrap()
            .iter()
            .find(|card| card["id"] == id)
            .unwrap();
        assert_eq!(card["abilities"][0]["trigger"]["target"], "card-play");
        assert_eq!(card["abilities"][0]["trigger"]["boundary"], "before");
        assert_eq!(
            card["abilities"][0]["selector"]["kind"],
            "owner_occupation_play"
        );
        assert_eq!(
            card["abilities"][0]["effect"]["gains"][0]["quantity"]["amount"],
            food
        );
    }
    for (id, input, rate, maximum) in [
        ("101075", "grain", 2, 2),
        ("101154", "grain", 3, 1),
        ("101300", "vegetable", 5, 1),
    ] {
        let card = defined
            .as_array()
            .unwrap()
            .iter()
            .find(|card| card["id"] == id)
            .unwrap();
        assert_eq!(
            card["conversions"][0]["input_per_unit"],
            serde_json::json!({(input):1})
        );
        assert_eq!(
            card["conversions"][0]["output_per_unit"],
            serde_json::json!({"food":rate})
        );
        assert_eq!(
            card["conversions"][0]["trigger"],
            serde_json::json!({"target":"harvest-feeding", "boundary":"during"})
        );
        assert_eq!(
            card["conversions"][0]["limit"],
            serde_json::json!({"kind":"input_per_opportunity", "maximum":maximum})
        );
    }
    for (id, options) in [
        (
            "101084",
            serde_json::json!([
                {"wood": 2, "reed": 1},
                {"clay": 2, "reed": 1}
            ]),
        ),
        ("101116", serde_json::json!([{"wood": 3}, {"clay": 3}])),
    ] {
        let card = defined
            .as_array()
            .unwrap()
            .iter()
            .find(|card| card["id"] == id)
            .unwrap();
        assert_eq!(card["cost"]["kind"], "resource_alternatives");
        assert_eq!(card["cost"]["options"], options);
        assert_eq!(card["printed_points"], 1);
    }
    for (id, occupations) in [("101031", 1), ("101108", 3)] {
        let card = defined
            .as_array()
            .unwrap()
            .iter()
            .find(|card| card["id"] == id)
            .unwrap();
        assert_eq!(
            card["cost"],
            serde_json::json!({"kind":"resources", "goods":{}})
        );
        assert_eq!(
            card["prerequisite"],
            serde_json::json!({
                "kind":"occupations_and_improvements",
                "occupations":occupations,
                "improvements":2
            })
        );
        assert_eq!(card["printed_points"], 1);
    }
    let chamberlain = catalog.iter().find(|card| card["id"] == "101238").unwrap();
    assert_eq!(chamberlain["source_id"], "101238");
    assert_eq!(chamberlain["kind"], "occupation");
    assert_eq!(chamberlain["printed_points"], 0);
    assert_eq!(
        chamberlain["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        chamberlain["prerequisite"],
        serde_json::json!({"kind":"none"})
    );
    assert_eq!(chamberlain["conversions"], serde_json::json!([]));
    assert_eq!(
        chamberlain["modifiers"],
        serde_json::json!([{"early_round_actions":{"first_round":11}}])
    );
    assert_eq!(chamberlain["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(
        chamberlain["abilities"][0]["selector"],
        serde_json::json!({"kind":"owner"})
    );
    assert_eq!(
        chamberlain["abilities"][0]["trigger"],
        serde_json::json!({"target":"round-start-phase","boundary":"end"})
    );
    assert_eq!(
        chamberlain["abilities"][0]["effect"],
        serde_json::json!({"kind":"reveal_future_round_actions"})
    );
    let all = game.ok(&["catalog", "--all"]);
    let cards = all.as_array().unwrap();
    let venus_metadata = cards.iter().find(|card| card["id"] == "107021").unwrap();
    assert_eq!(venus_metadata["deck"], "cz");
    assert!(venus_metadata["min_players"].is_null());
    assert_eq!(cards.len(), 1033);
    assert!(cards.iter().all(|card| card.get("name").is_none()));
    let ids: BTreeSet<_> = cards
        .iter()
        .map(|card| card["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 1033);
    for (id, minimum) in [("105001", 3), ("105002", 4), ("105003", 3), ("105004", 4)] {
        let metadata = cards.iter().find(|metadata| metadata["id"] == id).unwrap();
        assert_eq!(metadata["deck"], "o");
        assert_eq!(metadata["min_players"], minimum);
    }
    let bureaucrat_metadata = cards.iter().find(|card| card["id"] == "107007").unwrap();
    assert_eq!(bureaucrat_metadata["deck"], "cz");
    assert_eq!(bureaucrat_metadata["min_players"], 4);
    let hero_metadata = cards.iter().find(|card| card["id"] == "107005").unwrap();
    for id in ["107022", "107023"] {
        let minor = cards.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(minor["deck"], "cz");
        assert!(minor["min_players"].is_null());
    }
    assert_eq!(hero_metadata["deck"], "cz");
    assert_eq!(hero_metadata["min_players"], 1);
    let chapel_metadata = cards.iter().find(|card| card["id"] == "107017").unwrap();
    assert_eq!(chapel_metadata["deck"], "cz");
    assert!(chapel_metadata["min_players"].is_null());
    let nicholas_metadata = cards.iter().find(|card| card["id"] == "107012").unwrap();
    assert_eq!(nicholas_metadata["deck"], "cz");
    assert_eq!(nicholas_metadata["min_players"], 3);
    let bagpiper_metadata = cards.iter().find(|card| card["id"] == "107008").unwrap();
    assert_eq!(bagpiper_metadata["deck"], "cz");
    assert_eq!(bagpiper_metadata["min_players"], 3);
    let weekend_metadata = cards.iter().find(|card| card["id"] == "107002").unwrap();
    assert_eq!(weekend_metadata["deck"], "cz");
    assert_eq!(weekend_metadata["min_players"], 1);
    let governor_metadata = cards.iter().find(|card| card["id"] == "107001").unwrap();
    assert_eq!(governor_metadata["deck"], "cz");
    assert_eq!(governor_metadata["min_players"], 1);
    let robber_metadata = cards.iter().find(|card| card["id"] == "107011").unwrap();
    assert_eq!(robber_metadata["deck"], "cz");
    assert_eq!(robber_metadata["min_players"], 4);
    let coffee_metadata = cards.iter().find(|card| card["id"] == "105013").unwrap();
    assert_eq!(coffee_metadata["deck"], "o");
    assert!(coffee_metadata["min_players"].is_null());
    let environmentalist_metadata = cards.iter().find(|card| card["id"] == "105008").unwrap();
    assert_eq!(environmentalist_metadata["deck"], "o");
    assert_eq!(environmentalist_metadata["min_players"], 1);
    let singers_metadata = cards.iter().find(|card| card["id"] == "105009").unwrap();
    assert_eq!(singers_metadata["deck"], "o");
    assert_eq!(singers_metadata["min_players"], 1);
    let waltzer_metadata = cards.iter().find(|card| card["id"] == "105010").unwrap();
    assert_eq!(waltzer_metadata["deck"], "o");
    assert_eq!(waltzer_metadata["min_players"], 3);
    assert_eq!(
        catalog
            .iter()
            .filter(|card| card["kind"] != "major_improvement")
            .count(),
        1003
    );
    for (deck, count) in [
        ("e", 126),
        ("i", 91),
        ("k", 91),
        ("o", 24),
        ("z", 24),
        ("alpha", 23),
        ("cz", 24),
        ("g", 119),
        ("fl", 61),
        ("wa", 60),
        ("bi", 24),
        ("p", 24),
        ("fr", 120),
    ] {
        assert_eq!(
            cards
                .iter()
                .filter(|metadata| metadata["deck"] == deck
                    && catalog.iter().any(|card| card["id"] == metadata["id"]))
                .count(),
            count,
            "active {deck} hand-card count"
        );
    }
    let implemented_ids: BTreeSet<_> = catalog
        .iter()
        .map(|card| card["id"].as_str().unwrap())
        .collect();
    let unavailable = BTreeSet::from([
        "110007", "110018", "110019", "110020", "110023", "110032", "110040", "110046", "110050",
        "110056", "110057", "110058", "110072", "110074", "110075", "110078", "110083", "110107",
        "110110", "110115",
    ]);
    assert_eq!(
        implemented_ids,
        ids.difference(&unavailable).copied().collect()
    );
    let vagabond_metadata = cards.iter().find(|card| card["id"] == "105005").unwrap();
    assert_eq!(vagabond_metadata["deck"], "o");
    assert_eq!(vagabond_metadata["min_players"], 1);
    assert!(ids.contains("101001"));
    assert!(ids.contains("108001"));
    assert!(ids.contains("115001"));
    assert!(!ids.contains("104001"));
    assert!(!ids.contains("106001"));
    for (kind, count) in [
        ("major_improvement", 10),
        ("minor_improvement", 500),
        ("occupation", 523),
    ] {
        assert_eq!(
            cards.iter().filter(|card| card["kind"] == kind).count(),
            count
        );
    }
    assert!(!game.save.exists());
    assert_eq!(
        fs::read_dir(&game.directory).unwrap().count(),
        0,
        "catalog must not create a save directory or lock file"
    );
}

#[test]
fn harvest_livestock_cards_expose_during_thresholds_and_end_score_rules() {
    let game = GameFile::empty();
    let catalog = game.ok(&["catalog"]);
    let cards = catalog.as_array().unwrap();
    for (id, animal, thresholds, animals_per_point, printed_points) in [
        (
            "101133",
            "cattle",
            serde_json::json!([
                {"minimum":1,"amount":1},
                {"minimum":3,"amount":2},
                {"minimum":5,"amount":3}
            ]),
            2,
            0,
        ),
        (
            "101146",
            "sheep",
            serde_json::json!([
                {"minimum":1,"amount":1},
                {"minimum":4,"amount":2},
                {"minimum":7,"amount":3}
            ]),
            3,
            1,
        ),
        (
            "101246",
            "cattle",
            serde_json::json!([
                {"minimum":1,"amount":1},
                {"minimum":3,"amount":2},
                {"minimum":5,"amount":3}
            ]),
            2,
            0,
        ),
    ] {
        let card = cards.iter().find(|card| card["id"] == id).unwrap();
        assert_eq!(card["printed_points"], printed_points);
        assert_eq!(
            card["abilities"][0]["trigger"],
            serde_json::json!({"target":"harvest-field","boundary":"during"})
        );
        assert_eq!(
            card["abilities"][0]["condition"],
            serde_json::json!({
                "kind":"owner_has_at_least",
                "good":animal,
                "amount":1
            })
        );
        assert_eq!(
            card["abilities"][0]["effect"]["gains"][0]["quantity"],
            serde_json::json!({
                "kind":"by_animal_count",
                "animal":animal,
                "thresholds":thresholds
            })
        );
        assert_eq!(
            card["modifiers"][0],
            serde_json::json!({
                "end_score":{
                    "rule":{
                        "kind":"animal_group_bonus",
                        "animal":animal,
                        "animals_per_point":animals_per_point
                    }
                }
            })
        );
    }
}

#[test]
fn selected_decks_deal_unique_private_hands_and_survive_restart_and_replay() {
    let catalog = GameFile::empty().ok(&["catalog", "--all"]);
    let metadata: BTreeMap<_, _> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|card| (card["id"].as_str().unwrap(), card))
        .collect();
    for (requested, canonical) in [
        ("", vec!["e", "i", "k"]),
        ("e", vec!["e"]),
        ("i,e", vec!["e", "i"]),
        ("fr", vec!["fr"]),
    ] {
        let game = GameFile::empty();
        let initial = if requested.is_empty() {
            game.ok(&["new", "--seed", "9137"])
        } else {
            game.ok(&["new", "--seed", "9137", "--decks", requested])
        };
        assert_eq!(initial["decks"], serde_json::json!(canonical));
        let repeated = GameFile::empty();
        repeated.ok(&["new", "--seed", "9137", "--decks", &canonical.join(",")]);
        let mut all_hands = BTreeSet::new();
        let mut observations = Vec::new();
        for player in 0..5 {
            let viewer = player.to_string();
            let observation = game.ok(&["--viewer", &viewer, "show"]);
            assert_eq!(
                observation["cards"]["hand_counts"],
                serde_json::json!([14, 14, 14, 14, 14])
            );
            assert_eq!(observation["cards"]["hand_play_enabled"], true);
            let hand = observation["cards"]["hand"].as_array().unwrap();
            assert_eq!(hand.len(), 14);
            let mut kinds = BTreeMap::new();
            for id in hand {
                let id = id.as_str().unwrap();
                assert!(
                    all_hands.insert(id.to_string()),
                    "card dealt more than once: {id}"
                );
                let card = metadata[id];
                assert!(canonical.contains(&card["deck"].as_str().unwrap()));
                *kinds.entry(card["kind"].as_str().unwrap()).or_insert(0) += 1;
            }
            assert_eq!(kinds, [("minor_improvement", 7), ("occupation", 7)].into());
            let same = repeated.ok(&["--viewer", &viewer, "show"]);
            assert_eq!(same["cards"]["hand"], observation["cards"]["hand"]);
            assert_eq!(same["spaces"], observation["spaces"]);
            assert_eq!(same["lifecycle_trace"], observation["lifecycle_trace"]);
            let replay = game.ok(&["--viewer", &viewer, "replay"])["observation"].clone();
            assert_eq!(replay["cards"]["hand"], observation["cards"]["hand"]);
            assert_eq!(replay["decks"], observation["decks"]);
            observations.push(observation);
        }
        assert_eq!(all_hands.len(), 70);
        for observation in observations {
            let own: BTreeSet<_> = observation["cards"]["hand"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_str().unwrap())
                .collect();
            let serialized = observation.to_string();
            for other_id in all_hands.iter().filter(|id| !own.contains(id.as_str())) {
                assert!(
                    !serialized.contains(&format!("\"{other_id}\"")),
                    "another player's hand card leaked in observation: {other_id}"
                );
            }
        }
        assert_eq!(game.ok(&["show"]), initial);
        assert_eq!(game.ok(&["record"])["decks"], serde_json::json!(canonical));
    }
}

#[test]
fn invalid_or_duplicate_deck_inputs_do_not_create_a_save() {
    for selection in ["", "x", "e,e", "e,i,e", "e,unknown"] {
        let game = GameFile::empty();
        let result = game.run(&["new", "--decks", selection]);
        assert!(
            !result.status.success(),
            "accepted invalid deck selection: {selection:?}"
        );
        assert!(
            !game.save.exists(),
            "invalid setup created a save: {selection:?}"
        );
    }
}

#[test]
fn mixed_house_cost_cards_expose_exact_cost_modifiers_in_catalog() {
    let game = GameFile::empty();
    let catalog = game.ok(&["catalog"]);
    for (id, kind, modifier) in [
        (
            "101136",
            "minor_improvement",
            serde_json::json!({"reed_substitution":{"replacement":"wood","maximum":2}}),
        ),
        (
            "101294",
            "occupation",
            serde_json::json!("whole_reed_for_wood"),
        ),
        (
            "101272",
            "occupation",
            serde_json::json!({"frame_material_substitution":{"room_material":2,"renovation_material":1,"wood":1}}),
        ),
    ] {
        let card = catalog
            .as_array()
            .unwrap()
            .iter()
            .find(|card| card["id"] == id)
            .unwrap();
        assert_eq!(card["kind"], kind);
        assert_eq!(card["printed_points"], 0);
        assert_eq!(card["modifiers"], serde_json::json!([modifier]));
    }
    let roof = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101136")
        .unwrap();
    assert_eq!(
        roof["prerequisite"],
        serde_json::json!({"kind":"occupations","minimum":2})
    );
    assert!(!game.save.exists());
}

#[test]
fn o_therapist_catalog_preserves_the_optional_extra_and_foreign_replacement_contract() {
    let game = GameFile::empty();
    let catalog = game.ok(&["catalog"]);
    let therapist = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "105003")
        .unwrap();
    assert_eq!(therapist["source_id"], "105003");
    assert_eq!(therapist["kind"], "occupation");
    assert_eq!(therapist["printed_points"], 0);
    assert_eq!(
        therapist["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(therapist["additional_play_cost"], serde_json::json!({}));
    assert_eq!(
        therapist["self_before_payment_receipt"],
        serde_json::json!({})
    );
    assert_eq!(
        therapist["prerequisite"],
        serde_json::json!({"kind":"none"})
    );
    assert_eq!(therapist["conversions"], serde_json::json!([]));
    assert_eq!(therapist["modifiers"], serde_json::json!([]));
    assert_eq!(therapist["abilities"].as_array().unwrap().len(), 2);
    assert_eq!(
        therapist["abilities"][0]["trigger"],
        serde_json::json!({"target":"card-play","boundary":"after"})
    );
    assert_eq!(
        therapist["abilities"][0]["selector"],
        serde_json::json!({"kind":"owner_source_play"})
    );
    assert_eq!(therapist["abilities"][0]["execution"], "optional");
    assert_eq!(
        therapist["abilities"][0]["effect"],
        serde_json::json!({"kind":"grant_action","action":{
            "kind":"after_paying_supply","payment":{"food":2},"action":{
                "kind":"play_card","occupation_food_cost":0,"allow_occupation":true,"allow_minor":false
            }
        }})
    );
    assert_eq!(
        therapist["abilities"][1]["trigger"],
        serde_json::json!({"target":"card-play","boundary":"before"})
    );
    assert_eq!(
        therapist["abilities"][1]["selector"],
        serde_json::json!({"kind":"other_player_occupation_play"})
    );
    assert_eq!(therapist["abilities"][1]["execution"], "optional");
    assert_eq!(
        therapist["abilities"][1]["effect"],
        serde_json::json!({"kind":"replace_occupation"})
    );
    assert!(!game.save.exists());
}

#[test]
fn k_educator_catalog_exposes_optional_foreign_occupation_contract() {
    let game = GameFile::empty();
    let catalog = game.ok(&["catalog"]);
    let educator = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101271")
        .unwrap();
    assert_eq!(educator["kind"], "occupation");
    assert_eq!(
        educator["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        educator["abilities"][0]["trigger"],
        serde_json::json!({"target":"card-play","boundary":"after"})
    );
    assert_eq!(
        educator["abilities"][0]["selector"],
        serde_json::json!({"kind":"other_player_occupation_play"})
    );
    assert_eq!(educator["abilities"][0]["execution"], "optional");
    assert_eq!(
        educator["abilities"][0]["effect"],
        serde_json::json!({"kind":"educate_occupation"})
    );
    assert!(!game.save.exists());
}

#[test]
fn k_reed_hut_catalog_keeps_resident_separate_from_family_growth() {
    let game = GameFile::empty();
    let catalog = game.ok(&["catalog"]);
    let hut = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101138")
        .unwrap();
    assert_eq!(hut["kind"], "minor_improvement");
    assert_eq!(
        hut["cost"],
        serde_json::json!({"kind":"resources","goods":{"reed":4,"wood":1}})
    );
    assert_eq!(hut["printed_points"], 1);
    assert_eq!(hut["prerequisite"], serde_json::json!({"kind":"none"}));
    assert!(!game.save.exists());
}

#[test]
fn k_sawhorse_catalog_exposes_stable_and_ordinal_fence_modifiers() {
    let game = GameFile::empty();
    let catalog = game.ok(&["catalog"]);
    let sawhorse = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101121")
        .unwrap();
    assert_eq!(
        sawhorse["cost"],
        serde_json::json!({"kind":"resources","goods":{"wood":2}})
    );
    assert_eq!(sawhorse["prerequisite"], serde_json::json!({"kind":"none"}));
    assert_eq!(sawhorse["printed_points"], 0);
    assert_eq!(
        sawhorse["modifiers"],
        serde_json::json!(["free_next_stable", "free_every_third_fence"])
    );
    assert!(!game.save.exists());
}

#[test]
fn k_traveling_salesman_catalog_exposes_original_opportunity_replacement() {
    let game = GameFile::empty();
    let catalog = game.ok(&["catalog"]);
    let salesman = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101281")
        .unwrap();
    assert_eq!(salesman["kind"], "occupation");
    assert_eq!(
        salesman["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(
        salesman["modifiers"],
        serde_json::json!(["replace_original_improvement_opportunity"])
    );
    assert_eq!(salesman["printed_points"], 0);
    assert!(!game.save.exists());
}

#[test]
fn k_pieceworker_catalog_exposes_one_optional_simultaneous_purchase() {
    let game = GameFile::empty();
    let catalog = game.ok(&["catalog"]);
    let card = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == "101268")
        .unwrap();
    assert_eq!(card["kind"], "occupation");
    assert_eq!(
        card["cost"],
        serde_json::json!({"kind":"occupation_action_fee"})
    );
    assert_eq!(card["printed_points"], 0);
    assert_eq!(card["abilities"].as_array().unwrap().len(), 1);
    let ability = &card["abilities"][0];
    assert_eq!(ability["trigger"]["target"], "goods-take");
    assert_eq!(ability["trigger"]["boundary"], "during");
    assert_eq!(ability["execution"], "optional");
    assert_eq!(
        ability["effect"],
        serde_json::json!({"kind":"buy_action_goods"})
    );
    assert!(!game.save.exists());
}
