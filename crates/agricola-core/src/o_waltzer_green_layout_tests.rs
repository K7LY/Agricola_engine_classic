use super::*;

fn prepared(card: CardId) -> Game {
    let mut game = fixture(&[CardId::Waltzer, card], 2, 2);
    play(&mut game, 0, "occupation", CardId::Waltzer);
    let space = if cards::metadata(card).kind == cards::CardKind::Occupation {
        "p5_occupation_or_family_growth"
    } else {
        "starting_player"
    };
    play(&mut game, 1, space, card);
    drive(&mut game, |game| ready(game, 2));
    assert!(game.green_action_layout().is_some());
    game
}

fn green_fixed_pair(game: &mut Game) -> (String, String) {
    let layout = game.green_action_layout().unwrap().clone();
    let legal = game.legal_actions();
    let (green, fixed) = ["starting_player", "grain_seeds", "day_laborer"]
        .into_iter()
        .enumerate()
        .map(|(row, fixed)| (layout[row * 2 + 1].clone(), fixed.to_owned()))
        .find(|(green, fixed)| {
            legal.contains(&Command::Place {
                player: 0,
                worker: 0,
                space: green.clone(),
            }) && legal.contains(&Command::Place {
                player: 0,
                worker: 1,
                space: fixed.clone(),
            })
        })
        .expect("a printed green right-hand slot has a usable fixed neighbour");
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: green.clone(),
        },
    );
    handoff(game);
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: fixed.clone(),
    };
    assert!(
        game.legal_actions().contains(&second),
        "Waltzer establishes the actual shared edge"
    );
    apply(game, second);
    drive(game, settled);
    (green, fixed)
}

fn without_green(game: &Game, reserved: &[&str]) -> Command {
    if settled(game) && game.state.phase == Phase::Work {
        let legal = game.legal_actions();
        for preferred in [
            "day_laborer",
            "fishing",
            "grain_seeds",
            "reed_bank",
            "forest",
            "clay_pit",
            "starting_player",
            "plow_field",
            "major_or_minor",
            "build_rooms_or_stables",
        ] {
            if reserved.contains(&preferred) {
                continue;
            }
            if let Some(command) = legal.iter().find(
                |command| matches!(command, Command::Place { space, .. } if space == preferred),
            ) {
                return command.clone();
            }
        }
    }
    next(game)
}

fn work_end(game: &mut Game) {
    for _ in 0..1500 {
        if game.state.phase == Phase::ReturnHome
            && game.timing_observation().is_none()
            && game
                .state
                .lifecycle
                .front()
                .is_some_and(|step| step.event.operation.target == "return-home-phase")
        {
            return;
        }
        apply(game, without_green(game, &[]));
    }
    panic!("work-end rewards did not resolve");
}

fn food_from(game: &Game, card: CardId, round: u8) -> u32 {
    game.state
        .lifecycle_trace
        .iter()
        .filter_map(|event| {
            if event.round != round || event.boundary.is_some() {
                return None;
            }
            match &event.result {
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if source.card() == card =>
                {
                    Some(goods.get(&Good::Food).copied().unwrap_or(0))
                }
                _ => None,
            }
        })
        .sum()
}

#[test]
fn o_waltzer_green_layout_necklace_uses_the_actual_pair_edge_at_work_end() {
    let mut game = prepared(CardId::Necklace);
    let layout = game.green_action_layout().unwrap().clone();
    let rng = game.state.card_random;
    let pair = green_fixed_pair(&mut game);
    assert!(
        game.state.players[0]
            .workers
            .iter()
            .flatten()
            .any(|space| space == &pair.0)
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    work_end(&mut game);
    work_end(&mut restored);
    assert!(
        game == restored,
        "the saved green placement must preserve its reward"
    );
    assert_eq!(
        food_from(&game, CardId::Necklace, 2),
        1,
        "Necklace must recognize the same physical green-to-fixed edge as Waltzer"
    );
    assert_eq!(game.green_action_layout(), Some(&layout));
    assert_eq!(game.state.card_random, rng);
}

#[test]
fn o_waltzer_green_layout_family_counselor_counts_the_green_board_member() {
    let mut game = prepared(CardId::FamilyCounselor);
    green_fixed_pair(&mut game);
    work_end(&mut game);
    assert_eq!(food_from(&game, CardId::FamilyCounselor, 2), 1);
}

#[test]
fn o_waltzer_green_layout_family_counselor_knows_the_board_before_any_layout_draw() {
    let mut game = fixture(&[CardId::FamilyCounselor], 2, 2);
    play(&mut game, 0, "occupation", CardId::FamilyCounselor);
    drive(&mut game, |game| ready(game, 2));
    assert!(game.green_action_layout().is_none());
    let rng = game.state.card_random;
    place(&mut game, 0, "p5_wood_4");
    drive(&mut game, settled);
    place(&mut game, 1, "starting_player");
    drive(&mut game, settled);
    work_end(&mut game);
    assert_eq!(
        food_from(&game, CardId::FamilyCounselor, 2),
        1,
        "the six player-count cards are on the left board regardless of their order"
    );
    assert!(game.green_action_layout().is_none());
    assert_eq!(game.state.card_random, rng);
}

fn horizontal_green_pair(game: &mut Game) {
    let layout = game.green_action_layout().unwrap().clone();
    let legal = game.legal_actions();
    let (left, right) = layout
        .as_chunks::<2>()
        .0
        .iter()
        .find_map(|row| {
            let first = Command::Place {
                player: 0,
                worker: 0,
                space: row[0].clone(),
            };
            let second = Command::Place {
                player: 0,
                worker: 1,
                space: row[1].clone(),
            };
            (legal.contains(&first) && legal.contains(&second)).then_some((first, second))
        })
        .expect("at least one green row accepts two actual people");
    apply(game, left);
    handoff(game);
    assert!(game.legal_actions().contains(&right));
    apply(game, right);
    drive(game, settled);
}

#[test]
fn o_waltzer_green_layout_recluse_shares_columns_with_other_players() {
    for blocked in [false, true] {
        let mut game = prepared(CardId::Recluse);
        horizontal_green_pair(&mut game);
        if blocked {
            let layout = game.green_action_layout().unwrap().clone();
            for (player, column) in [(1, 0), (2, 1)] {
                let command = game
                    .legal_actions()
                    .into_iter()
                    .find(|command| {
                        matches!(command, Command::Place { player: actor, worker: 0, space }
                        if *actor == player && layout.iter().position(|id| id == space)
                            .is_some_and(|index| index % 2 == column))
                    })
                    .expect("another player can occupy each remaining green column");
                apply(&mut game, command);
                drive(&mut game, settled);
            }
        }
        work_end(&mut game);
        assert_eq!(
            food_from(&game, CardId::Recluse, 2),
            u32::from(!blocked),
            "only a green column without another player's person qualifies"
        );
    }
}

fn place_reserved(game: &mut Game, worker: usize, space: &str, reserved: &[&str]) {
    let round = game.state.round;
    let desired = Command::Place {
        player: 0,
        worker,
        space: space.into(),
    };
    for _ in 0..1500 {
        assert_eq!(
            game.state.round, round,
            "the reserved placement must happen this round"
        );
        if game.legal_actions().contains(&desired) {
            apply(game, desired);
            return;
        }
        let command = if game.state.current_player != Some(0) {
            without_green(game, reserved)
        } else {
            next(game)
        };
        apply(game, command);
    }
    panic!("owner's reserved placement did not become available");
}

#[test]
fn o_waltzer_green_layout_stage_counts_a_green_placement_on_the_left_board() {
    let mut game = fixture(&[CardId::Waltzer, CardId::Stage], 4, 4);
    play(&mut game, 0, "occupation", CardId::Waltzer);
    play(&mut game, 1, "starting_player", CardId::Stage);
    for _ in 0..8000 {
        if ready(&game, 8) {
            break;
        }
        let command = next(&game);
        apply(&mut game, command);
    }
    assert!(ready(&game, 8));
    horizontal_green_pair(&mut game);
    let right_board = game.round_order[7].clone();
    place_reserved(&mut game, 2, "forest", &["forest", &right_board]);
    drive(&mut game, settled);
    place_reserved(&mut game, 3, &right_board, &[&right_board]);
    drive(&mut game, settled);
    assert!(
        game.state.players[0]
            .workers
            .iter()
            .flatten()
            .all(
                |space| board_layout::GREEN_ACTIONS.contains(&space.as_str())
                    || space == "forest"
                    || space == &right_board
            ),
        "the green actions alone must provide the left-board placements"
    );
    work_end(&mut game);
    assert_eq!(
        food_from(&game, CardId::Stage, 8),
        1,
        "a green action provides Stage's left-board placement"
    );
}

#[test]
fn o_waltzer_green_layout_necklace_keeps_the_existing_cross_board_seam() {
    let mut game = prepared(CardId::Necklace);
    place(&mut game, 0, "grain_seeds");
    drive(&mut game, settled);
    place(&mut game, 1, "forest");
    drive(&mut game, settled);
    work_end(&mut game);
    assert_eq!(
        food_from(&game, CardId::Necklace, 2),
        1,
        "Necklace has no Waltzer same-board restriction"
    );
}
