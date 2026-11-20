use super::*;

#[test]
fn o_opinion_leader_executes_its_printed_round_start_offer() {
    let card =
        cards::card(CardId::try_from(105006).unwrap()).expect("classic Opinion Leader executes");
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(cards::metadata(CardId::OpinionLeader).min_players, Some(3));
    assert_eq!(card.abilities.len(), 1);
    assert_eq!(
        card.abilities[0].trigger.target,
        cards::Target::RoundStartPhase
    );
    assert_eq!(card.abilities[0].trigger.boundary, Boundary::End);
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("opinion-{}", game.ledger.len()), command)
        .unwrap();
}
fn step(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map(|c| Command::ChooseEffect {
                player: timing.player,
                key: c.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    let actions = game.legal_actions();
    actions.iter().find(|c| matches!(c, Command::FinishAction { .. })).or_else(|| actions.iter().find(|c| {
        matches!(c,Command::Place{space,..} if space != "starting_player" && game.state.spaces.iter().any(|s| s.id==*space && (!s.refill.is_empty() || !s.immediate.is_empty())))
    })).cloned().unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..500 {
        if stop(game) {
            return;
        }
        let command = step(game);
        apply(game, command);
    }
    panic!("bounded Opinion Leader continuation");
}
fn place(game: &mut Game, player: usize, space: &str) {
    let worker = game.state.players[player]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
}
fn claim_fixture(space: &str) -> Game {
    let mut game = Game::new(9137, 2).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::OpinionLeader],
        vec![],
        vec![],
        vec![CardId::Spindle],
        vec![],
    ])
    .unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::OpinionLeader,
            &goods(&[(Good::Food, 20)]),
            cards::CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    game.state.players[3].inventory.insert(Good::Wood, 1);
    let source = AbilityReceiptSource {
        key: abilities::BoundaryKey::Ability {
            instance_id: activation,
            ability_index: 0,
        },
        source: game
            .state
            .card_table
            .rule_source(0, CardId::OpinionLeader)
            .unwrap(),
        trigger_event_id: activation,
    };
    game.claim_action_space(0, source, space.into()).unwrap();
    game
}

#[test]
fn o_opinion_leader_pure_accumulation_is_excluded_and_claim_expires() {
    let game = claim_fixture("starting_player");
    let spaces = game.claimable_action_space_ids();
    for id in ["forest", "clay_pit", "reed_bank", "fishing"] {
        assert!(!spaces.contains(&id.into()));
    }
    for id in [
        "starting_player",
        "occupation",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
    ] {
        assert!(spaces.contains(&id.into()));
    }
    for viewer in 0..5 {
        assert_eq!(
            game.observe(viewer).unwrap().action_space_claim,
            game.public_action_space_claim()
        );
    }
    let mut next = game.clone();
    next.state.round += 1;
    assert!(next.public_action_space_claim().is_none());
    next.state.round -= 1;
    next.state.phase = Phase::RoundEnd;
    assert!(next.public_action_space_claim().is_none());
}

#[test]
fn o_opinion_leader_first_start_player_wins_and_later_user_can_play_minor() {
    let mut game = claim_fixture("starting_player");
    for player in [2, 3, 4, 0, 1] {
        assert_eq!(game.state.current_player, Some(player));
        place(&mut game, player, "starting_player");
        if player == 3 {
            until(&mut game, |g| {
                g.legal_actions().iter().any(|c| {
                    matches!(
                        c,
                        Command::ChooseCard {
                            card: CardId::Spindle,
                            ..
                        }
                    )
                })
            });
            apply(
                &mut game,
                Command::ChooseCard {
                    player,
                    card: CardId::Spindle,
                    cost: cards::CostChoice::Resources,
                },
            );
        }
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.starting_player, 2);
    }
    assert!(
        game.state
            .card_table
            .owned(3)
            .unwrap()
            .contains(&CardId::Spindle)
    );
    assert_eq!(game.state.players[3].inventory.get(&Good::Wood), None);
    assert_eq!(game.space_occupants("starting_player").len(), 5);
    let before = game.clone();
    assert!(
        game.apply(
            "second-own-visit",
            Command::Place {
                player: 2,
                worker: 1,
                space: "starting_player".into()
            }
        )
        .is_err()
    );
    assert!(game == before, "rejected repeat must preserve the game");
    game.state.players[2].workers[0] = Some("forest".into());
    assert!(
        game.placement_permission(2, crate::WorkerRef::Family { index: 0 }, "starting_player")
            .is_err()
    );
}

#[test]
fn o_opinion_leader_normal_e_o_round_claim_save_retry_undo_record() {
    let mut game = Game::with_decks(10, 0, vec![Deck::E, Deck::O]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::OpinionLeader)
    );
    place(&mut game, 0, "occupation");
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::OpinionLeader,
                    ..
                }
            )
        })
    });
    let command = game
        .card_choices_for_card_at(0, "occupation", CardId::OpinionLeader)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, command);
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::OpinionLeader)
        })
    });
    assert_eq!(game.round(), 2);
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::OpinionLeader)
        .unwrap();
    let command = Command::ChooseEffectOption {
        player: 0,
        key: choice.key,
        option: EffectOption::ActionSpace {
            space: "starting_player".into(),
        },
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let result = game.apply("normal-opinion-claim", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-opinion-claim", command.clone()).unwrap(),
        result
    );
    restored.apply("normal-opinion-claim", command).unwrap();
    assert!(game == restored, "save continuation must preserve the game");
    until(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    place(&mut game, 0, "forest");
    until(&mut game, |g| {
        g.state.current_player == Some(1)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    place(&mut game, 1, "starting_player");
    until(&mut game, |g| {
        g.state.current_player == Some(2)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.starting_player, 1);
    let checkpoint = game.clone();
    place(&mut game, 2, "starting_player");
    until(&mut game, |g| {
        g.state.current_player == Some(3)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.starting_player, 1);
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 2 });
    assert!(undone.state == checkpoint.state, "Undo must restore state");
    assert!(
        undone.record() == checkpoint.record(),
        "Undo must restore record"
    );
    for player in [3, 4, 0] {
        place(&mut game, player, "starting_player");
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.starting_player, 1);
    }
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "replay must restore state"
    );
    assert!(replay.record() == record, "replay must restore record");
    until(&mut game, |g| {
        g.round() == 3
            && g.state.current_player == Some(1)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    assert!(game.public_action_space_claim().is_none());
    assert_eq!(game.state.round_starting_player, 1);
    place(&mut game, 1, "forest");
    until(&mut game, |g| {
        g.state.current_player == Some(2)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    place(&mut game, 2, "starting_player");
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.starting_player, 2);
}
