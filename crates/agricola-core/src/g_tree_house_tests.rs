use super::*;

fn tree() -> CardId {
    CardId::try_from(108116).unwrap()
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-tree-{}", game.ledger.len()), command)
        .unwrap();
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..160 {
        if stop(game) {
            return;
        }
        let command = if let Some(t) = game.timing_observation() {
            t.choices
                .iter()
                .find(|c| c.execution == abilities::Execution::Mandatory)
                .map_or(Command::FinishTiming { player: t.player }, |c| {
                    Command::ChooseEffect {
                        player: t.player,
                        key: c.key,
                    }
                })
        } else {
            game.recommend().unwrap()
        };
        apply(game, command);
    }
    panic!("short tree house continuation");
}

fn fixture(material: farm::HouseMaterial) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 10), (Good::Reed, 10)]);
    game.state.card_table = CardTable::new([
        vec![
            tree(),
            CardId::Woodcutter,
            CardId::Academic,
            CardId::MasterBrewer,
            CardId::GuestWorker,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in [
        CardId::Woodcutter,
        CardId::Academic,
        CardId::MasterBrewer,
        tree(),
    ] {
        let ready = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, event).unwrap();
    }
    while game.state.players[0].farm.material() != material {
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Renovate {
                route: farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
    }
    game
}

#[test]
fn g_tree_house_has_printed_cost_and_three_occupation_prerequisite() {
    let d = cards::card(tree()).unwrap();
    assert_eq!(
        d.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 2), (Good::Reed, 1)])
        }
    );
    assert_eq!(
        d.prerequisite,
        cards::Prerequisite::Occupations { minimum: 3 }
    );
    assert_eq!(d.printed_points, 0);
}

#[test]
fn g_tree_house_capacity_tracks_live_house_and_does_not_add_rooms_or_points() {
    for (material, capacity) in [
        (farm::HouseMaterial::Wood, 0),
        (farm::HouseMaterial::Clay, 1),
        (farm::HouseMaterial::Stone, 1),
    ] {
        let mut game = fixture(material);
        assert_eq!(game.vacant_family_rooms(0), capacity);
        assert_eq!(game.card_farm_facts(0).vacant_family_rooms, 0);
        assert_eq!(game.family_growth_capacity(0, true), capacity);
        assert_eq!(game.state.players[0].farm.room_count(), 2);
        assert_eq!(game.state.players[0].farm.family_room_count(), 2);
        let score = game.state.players[0]
            .farm
            .score(&game.state.players[0].inventory);
        game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
        assert_eq!(game.vacant_family_rooms(0), 0);
        assert_eq!(
            game.state.players[0]
                .farm
                .score(&game.state.players[0].inventory),
            score
        );
    }
}

#[test]
fn g_tree_house_does_not_satisfy_guest_worker_room_prerequisite() {
    let mut game = fixture(farm::HouseMaterial::Clay);
    assert_eq!(game.family_growth_capacity(0, true), 1);
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::GuestWorker)
            .is_empty()
    );

    let cell = farm::CellId::new(4, 2).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell],
        })
        .unwrap()
        .0
        .convert_stable_to_family_room(cell)
        .unwrap();
    assert!(
        !game
            .card_choices_for_card_at(0, "starting_player", CardId::GuestWorker)
            .is_empty()
    );
}

#[test]
fn g_tree_house_composes_with_a_converted_stable_and_keeps_family_supply_limit() {
    let mut game = fixture(farm::HouseMaterial::Clay);
    let cell = farm::CellId::new(4, 2).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell],
        })
        .unwrap()
        .0
        .convert_stable_to_family_room(cell)
        .unwrap();
    assert_eq!(game.vacant_family_rooms(0), 2);
    assert_eq!(game.family_growth_capacity(0, true), 2);
    assert_eq!(game.state.players[0].farm.room_count(), 2);
    game.state.players[0].workers.resize(5, None);
    assert_eq!(game.family_growth_capacity(0, true), 0);
}

#[test]
fn g_tree_house_actual_growth_uses_one_extra_place_and_save_retry_undo() {
    let mut game = fixture(farm::HouseMaterial::Clay);
    game.state.round = 6;
    game.state
        .spaces
        .push(round_space("family_growth_then_minor"));
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseFamilyGrowth { player: 0 })
    });
    let command = Command::ChooseFamilyGrowth { player: 0 };
    let receipt = game.apply("tree-growth", command.clone()).unwrap();
    assert_eq!(game.apply("tree-growth", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.vacant_family_rooms(0), 0);
    assert!(!game.can_grant_family_growth(
        0,
        cards::FamilyGrowthRoomRule::VacantRoomsOnly,
        1,
        None
    ));
    assert_eq!(game.state.players[0].farm.room_count(), 2);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
