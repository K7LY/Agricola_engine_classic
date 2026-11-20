use super::*;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("opinion-foreman-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn next(game: &Game) -> Command {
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
    let legal = game.legal_actions();
    if game
        .state
        .pending
        .as_ref()
        .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        && game.state.lifecycle.is_empty()
    {
        if let Some(command) = legal
            .iter()
            .find(|command| matches!(command, Command::FinishAction { .. }))
        {
            return command.clone();
        }
        return game.recommend().expect("mandatory action continuation");
    }
    for space in [
        "day_laborer",
        "fishing",
        "reed_bank",
        "clay_pit",
        "p5_clay_3",
        "p5_wood_4",
        "forest",
        "p5_reed_stone_wood",
        "grain_seeds",
        "plow_field",
    ] {
        if let Some(command) = legal
            .iter()
            .find(|command| matches!(command, Command::Place { space: id, .. } if id == space))
        {
            return command.clone();
        }
    }
    game.recommend().unwrap_or(Command::Advance)
}

#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1500 {
        if stop(game) {
            return;
        }
        let command = next(game);
        apply(game, command);
    }
    panic!("Opinion Leader/Foreman boundary not reached");
}

fn finish(game: &mut Game) {
    until(game, settled);
}

fn choose_space(game: &mut Game, card: CardId) {
    until(game, |game| {
        game.round() == 2
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == card)
        .unwrap();
    apply(
        game,
        Command::ChooseEffectOption {
            player: timing.player,
            key: choice.key,
            option: EffectOption::ActionSpace {
                space: "starting_player".into(),
            },
        },
    );
}

fn fixture() -> Game {
    let mut game = Game::new(105_006, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::OpinionLeader, CardId::Foreman],
        vec![CardId::Spindle],
        vec![CardId::FishingRod],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in [CardId::OpinionLeader, CardId::Foreman] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Food, 20)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    for player in [1, 2] {
        game.state.players[player].inventory.insert(Good::Wood, 1);
    }
    choose_space(&mut game, CardId::OpinionLeader);
    choose_space(&mut game, CardId::Foreman);
    until(&mut game, |game| {
        game.round() == 2 && game.state.current_player == Some(0) && settled(game)
    });
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|space| space.id == "starting_player")
            .unwrap()
            .accumulation,
        goods(&[(Good::Food, 1)])
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.starting_player, 0);
    game
}

#[test]
fn o_opinion_foreman_starting_player_keeps_first_user_and_both_minor_opportunities() {
    let mut game = fixture();
    for (player, card) in [(1, CardId::Spindle), (2, CardId::FishingRod)] {
        let before = game.state.clone();
        let food = game.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        let wood = game.state.players[player]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0);
        let place = Command::Place {
            player,
            worker: 0,
            space: "starting_player".into(),
        };
        let id = format!("opinion-foreman-sp-{player}");
        let receipt = game.apply(&id, place.clone()).unwrap();
        assert_eq!(game.apply(&id, place.clone()).unwrap(), receipt);
        let choose = Command::ChooseCard {
            player,
            card,
            cost: CostChoice::Resources,
        };
        until(&mut game, |game| {
            game.legal_actions().contains(&choose) || settled(game)
        });
        assert_eq!(
            game.state.starting_player, 1,
            "the first actual user must keep the next starting-player right"
        );
        assert!(
            game.legal_actions().contains(&choose),
            "Foreman Food must not skip the ordinary minor opportunity"
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        apply(&mut game, choose.clone());
        apply(&mut restored, choose);
        finish(&mut game);
        finish(&mut restored);
        assert!(
            game == restored,
            "claimed Starting Player save/load diverged"
        );
        assert!(game.state.card_table.owned(player).unwrap().contains(&card));
        assert_eq!(
            game.state.players[player]
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0),
            wood - 1
        );
        assert_eq!(
            game.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            food + u32::from(player == 1)
        );
        let action = game
            .state
            .trace
            .iter()
            .skip(game.state.round_context.work_trace_start)
            .find(|event| {
                event.actor == player
                    && event.space == "starting_player"
                    && event.stage == Stage::ActionUseBody
            })
            .unwrap();
        let action_id = action.operation.as_ref().unwrap().event_id;
        let food_receipts: Vec<_> = game
            .state
            .trace
            .iter()
            .skip(game.state.round_context.work_trace_start)
            .filter(|event| {
                event.actor == player
                    && event.space == "starting_player"
                    && event.stage == Stage::GoodsReceiveBody
            })
            .flat_map(|event| &event.goods)
            .collect();
        assert_eq!(food_receipts.len(), usize::from(player == 1));
        if let Some(fact) = food_receipts.first() {
            assert_eq!(fact.goods, goods(&[(Good::Food, 1)]));
            assert_eq!(fact.cause.event_id, action_id);
            assert!(
                matches!(&fact.from, GoodsSource::ActionSpace { space } if space == "starting_player")
            );
        }
        assert_eq!(game.state.starting_player, 1);
        let once = game.clone();
        game.apply(&id, place).unwrap();
        assert!(
            game == once,
            "retry repeated Food, the minor or starting-player rights"
        );
        let mut undone = game.clone();
        apply(&mut undone, Command::Undo { player });
        assert!(
            undone.state == before,
            "Undo lost the claim, Food, minor or starting-player right"
        );
    }
    assert_eq!(game.space_occupants("starting_player").len(), 2);
}
