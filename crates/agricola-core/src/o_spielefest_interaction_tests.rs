use super::*;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("spielefest-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn next_command(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map(|choice| Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    let actions = game.legal_actions();
    for space in [
        "day_laborer",
        "fishing",
        "reed_bank",
        "clay_pit",
        "p5_clay_3",
        "grain_seeds",
        "p5_wood_4",
        "forest",
        "p5_reed_stone_wood",
        "plow_field",
    ] {
        if let Some(command) = actions.iter().find(
            |command| matches!(command, Command::Place { space: actual, .. } if actual == space),
        ) {
            return command.clone();
        }
    }
    game.recommend().expect("fixture has a legal continuation")
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_000 {
        if stop(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!("Spielefest interaction did not reach its expected boundary");
}

fn finish_action(game: &mut Game) {
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}

fn turn(game: &mut Game, round: u8, player: usize) {
    drive(game, |game| {
        game.state.round == round
            && game.state.current_player == Some(player)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            player,
            card,
            &goods(&[(Good::Wood, 20), (Good::Food, 20)]),
            CostChoice::Resources,
            Some(0),
            game.state.round,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    game.create_card_action_space(player, card, activation)
        .unwrap();
}

fn fixture(owner_cards: &[CardId], actor_cards: &[CardId], owner_hand: &[CardId]) -> Game {
    let mut game = Game::new(105_014, 0).unwrap();
    let prerequisite = [
        CardId::Woodcutter,
        CardId::WellBuilder,
        CardId::ClayPlasterer,
    ];
    game.state.card_table = CardTable::new(std::array::from_fn(|player| match player {
        0 => prerequisite
            .into_iter()
            .chain(std::iter::once(CardId::Spielefest))
            .chain(owner_cards.iter().copied())
            .chain(owner_hand.iter().copied())
            .collect(),
        1 => actor_cards.to_vec(),
        _ => vec![],
    }))
    .unwrap();
    for card in prerequisite
        .into_iter()
        .chain(std::iter::once(CardId::Spielefest))
        .chain(owner_cards.iter().copied())
    {
        activate(&mut game, 0, card);
    }
    for &card in actor_cards {
        activate(&mut game, 1, card);
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    game
}

fn visit(game: &mut Game, player: usize) {
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::Place { player: actor, space, .. }
                if *actor == player && space == "spielefest")
        })
        .expect("visitor has an available Spielefest placement");
    apply(game, command);
    finish_action(game);
}

#[test]
fn o_spielefest_interaction_repeated_round_visits_keep_points_and_normal_occupancy() {
    let mut game = fixture(&[], &[], &[]);
    visit(&mut game, 0);
    game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
    let duplicate = Command::Place {
        player: 1,
        worker: 0,
        space: "spielefest".into(),
    };
    assert!(!game.legal_actions().contains(&duplicate));
    let before = game.clone();
    assert!(game.apply("occupied-spielefest", duplicate).is_err());
    assert!(game == before, "occupied visit leaves the game unchanged");

    turn(&mut game, 2, 0);
    assert!(game.space_occupants("spielefest").is_empty());
    visit(&mut game, 0);
    assert_eq!(
        action_spaces::earned_card_action_space_points(&game.state.trace, 0),
        4
    );
    assert_eq!(game.calculate_outcome().scores[0].cards, 6);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.actor == 0 && event.stage == Stage::ActionUseBody)
            .filter(|event| event.action_use.as_ref().is_some_and(|fact| {
                fact.card_space_bonus
                    .is_some_and(|bonus| bonus.source.card == CardId::Spielefest)
            }))
            .count(),
        2
    );
}

#[test]
fn o_spielefest_interaction_madonna_return_removes_printed_points_but_keeps_visitors_bonus() {
    let mut game = fixture(&[CardId::FishingRod], &[], &[CardId::MadonnaStatue]);
    visit(&mut game, 0);
    turn(&mut game, 2, 1);
    game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
    visit(&mut game, 1);
    turn(&mut game, 2, 0);

    let place = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::Place { player: 0, space, .. }
                if space == "starting_player")
        })
        .expect("owner can play the Madonna Statue");
    apply(&mut game, place);
    let return_cards = Command::ChooseCard {
        player: 0,
        card: CardId::MadonnaStatue,
        cost: CostChoice::ReturnImprovements {
            cards: vec![CardId::FishingRod, CardId::Spielefest],
        },
    };
    drive(&mut game, |game| {
        game.legal_actions().contains(&return_cards)
    });
    apply(&mut game, return_cards);
    finish_action(&mut game);

    let owned = game.state.card_table.owned(0).unwrap();
    assert!(owned.contains(&CardId::MadonnaStatue));
    assert!(!owned.contains(&CardId::Spielefest));
    assert!(
        game.state
            .card_table
            .activation(CardId::Spielefest)
            .is_none()
    );
    assert_eq!(
        action_spaces::earned_card_action_space_points(&game.state.trace, 0),
        2
    );
    assert_eq!(
        action_spaces::earned_card_action_space_points(&game.state.trace, 1),
        2
    );
    let scores = game.calculate_outcome().scores;
    assert_eq!(scores[0].cards, 4, "Madonna Statue 2 plus earned visit 2");
    assert_eq!(scores[1].cards, 2, "guest retains its own earned visit");
    assert!(game.action_space_fee(1, "spielefest").is_err());
    assert!(
        !game.legal_actions().iter().any(
            |command| matches!(command, Command::Place { space, .. } if space == "spielefest")
        )
    );
}

#[test]
fn o_spielefest_interaction_stale_owner_or_activation_cannot_charge_or_award_points() {
    for change_owner in [false, true] {
        let mut game = fixture(&[], &[], &[]);
        game.state.current_player = Some(1);
        game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
        let quoted = game.action_space_fee(1, "spielefest").unwrap().unwrap();
        let space = game
            .state
            .spaces
            .iter_mut()
            .find(|space| space.id == "spielefest")
            .unwrap();
        let action_spaces::ActionSpaceSource::Card { source } = &mut space.source else {
            panic!("Spielefest has a physical card source");
        };
        if change_owner {
            source.owner = 2;
        } else {
            source.activation_event_id += 1;
        }
        let before = game.clone();
        assert!(game.action_space_fee(0, "spielefest").is_err());
        assert!(game.action_space_fee(1, "spielefest").is_err());
        assert!(game.transfer_action_space_fee(1, &quoted).is_err());
        let command = Command::Place {
            player: 1,
            worker: 0,
            space: "spielefest".into(),
        };
        assert!(!game.legal_actions().contains(&command));
        assert!(game.apply("stale-spielefest", command).is_err());
        assert!(game == before, "stale source cannot mutate the game");
        assert_eq!(
            action_spaces::earned_card_action_space_points(&game.state.trace, 1),
            0
        );
    }
}

#[test]
fn o_spielefest_interaction_fee_and_points_create_no_pieceworker_goods_receipt() {
    let mut game = fixture(&[CardId::MailCoachDriver], &[CardId::Pieceworker], &[]);
    game.state.current_player = Some(1);
    game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "spielefest".into(),
        },
    );
    for _ in 0..300 {
        if let Some(timing) = game.timing_observation() {
            assert!(
                timing
                    .choices
                    .iter()
                    .all(|choice| choice.source_card != CardId::Pieceworker)
            );
        }
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command = next_command(&game);
        apply(&mut game, command);
    }
    assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert!(game.state.players[1].inventory.is_empty());
    assert!(game.deferred_action_receipts().is_empty());
    assert!(
        !game
            .state
            .trace
            .iter()
            .any(|event| { matches!(event.stage, Stage::GoodsTakeBody | Stage::GoodsReceiveBody) })
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && matches!(&event.result,
                        Some(rounds::LifecycleResult::PlayerTransfer { recipient: 0, goods: transferred })
                        if transferred == &goods(&[(Good::Food, 1)]))
            })
            .count(),
        1
    );
    assert_eq!(
        action_spaces::earned_card_action_space_points(&game.state.trace, 1),
        2
    );
}
