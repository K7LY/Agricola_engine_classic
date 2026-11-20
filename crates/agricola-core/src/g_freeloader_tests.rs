use super::*;

fn game_with_freeloader(starting: usize, active: bool) -> Game {
    let mut game = Game::new(39, starting).unwrap();
    game.state.card_table =
        CardTable::new([vec![CardId::Freeloader], vec![], vec![], vec![], vec![]]).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 10), (Good::Wood, 10), (Good::Reed, 10)]);
    }
    if active {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::Freeloader,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game
}

#[track_caller]
fn apply(game: &mut Game, command: Command) {
    let description = format!("{command:?}");
    game.apply(
        &format!("freeloader-integration-{}", game.ledger.len()),
        command,
    )
    .unwrap_or_else(|error| panic!("{description}: {error}"));
}

fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..500 {
        if ready(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
                .map_or(
                    Command::FinishTiming {
                        player: timing.player,
                    },
                    |choice| Command::ChooseEffect {
                        player: timing.player,
                        key: choice.key,
                    },
                )
        } else {
            game.legal_actions()
                .into_iter()
                .find(|command| matches!(command, Command::Advance | Command::FinishAction { .. }))
                .or_else(|| game.recommend())
                .expect("the short work phase can continue")
        };
        apply(game, command);
    }
    panic!("the expected work-phase decision did not appear");
}

fn settled_for(game: &Game, player: usize) -> bool {
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.current_player == Some(player)
}

#[test]
fn freeloader_can_build_on_the_occupied_empty_traveling_players_space() {
    let mut game = game_with_freeloader(4, true);
    let space = "p5_build_room_or_traveling_players";
    apply(
        &mut game,
        Command::Place {
            player: 4,
            worker: 0,
            space: space.into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::ChooseTravelingPlayers { player: 4 })
    });
    apply(&mut game, Command::ChooseTravelingPlayers { player: 4 });
    until(&mut game, |game| settled_for(game, 0));
    assert_eq!(game.state.players[4].inventory.get(&Good::Food), Some(&11));
    assert!(
        game.state
            .spaces
            .iter()
            .find(|action| action.id == space)
            .unwrap()
            .accumulation
            .is_empty()
    );

    let placement = Command::Place {
        player: 0,
        worker: 0,
        space: space.into(),
    };
    assert!(game.legal_actions().contains(&placement));
    apply(&mut game, placement);
    let room = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: farm::FarmPlan::Build {
            rooms: vec![farm::CellId::new(2, 0).unwrap()],
            stables: vec![],
        },
        room_costs: vec![cards::RoomCostChoice::Ordinary],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    until(&mut game, |game| game.legal_actions().contains(&room));
    let empty_travel = Command::ChooseTravelingPlayers { player: 0 };
    assert!(!game.legal_actions().contains(&empty_travel));
    let before = game.clone();
    assert!(game.apply("freeloader-empty-travel", empty_travel).is_err());
    assert_eq!(game, before);
    apply(&mut game, room);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&5));
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), Some(&8));
    assert_eq!(game.space_occupants(space).len(), 2);
}

#[test]
fn playing_freeloader_after_a_placement_does_not_grant_another_first_person() {
    let mut game = game_with_freeloader(0, false);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let play = Command::ChooseCard {
        player: 0,
        card: CardId::Freeloader,
        cost: CostChoice::Resources,
    };
    until(&mut game, |game| game.legal_actions().contains(&play));
    apply(&mut game, play);
    until(&mut game, |game| settled_for(game, 1));
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Freeloader)
    );
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    until(&mut game, |game| settled_for(game, 0));
    let occupied = Command::Place {
        player: 0,
        worker: 1,
        space: "day_laborer".into(),
    };
    assert!(!game.legal_actions().contains(&occupied));
    let before = game.clone();
    assert!(game.apply("freeloader-second-person", occupied).is_err());
    assert_eq!(game, before);
    assert!(game.legal_actions().contains(&Command::Place {
        player: 0,
        worker: 1,
        space: "starting_player".into(),
    }));
}
