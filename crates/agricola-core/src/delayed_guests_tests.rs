use super::*;
use crate::worker_availability::{GuestPlacementTiming, GuestUseDecision};
use crate::z_family_turn_tests::{apply, choose_card, drive, fixture, until_card_choice};

fn add_guest(game: &mut Game, player: usize) {
    game.state.players[player].guest_workers.push(GuestWorker {
        timing: GuestPlacementTiming::AfterOrdinaryPeople,
        use_decision: GuestUseDecision::Undecided,
        round: game.state.round,
        space: None,
    });
}

fn finish_other_families(game: &mut Game) {
    for player in &mut game.state.players[1..] {
        player.workers.fill(Some("fixture-finished".into()));
    }
}

fn forest_offer(guest_owners: &[usize]) -> Game {
    let mut game = fixture(&[]);
    finish_other_families(&mut game);
    game.state.players[0].workers[1] = Some("fixture-finished".into());
    for &owner in guest_owners {
        add_guest(&mut game, owner);
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    drive(&mut game, |game| {
        game.eligible_delayed_guest_offer().is_some()
    });
    assert_eq!(game.delayed_guest_offer(), None);
    assert!(game.legal_actions().contains(&Command::Advance));
    drive(&mut game, |game| game.delayed_guest_offer().is_some());
    game
}

fn decide(game: &mut Game, player: usize, guest: usize, use_guest: bool) {
    apply(
        game,
        Command::ChooseDelayedGuest {
            player,
            guest,
            use_guest,
        },
    );
}

fn gentleman_food(game: &Game) -> Vec<u32> {
    game.state
        .lifecycle_trace
        .iter()
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                if entry.boundary.is_none() && source.card() == CardId::Gentleman =>
            {
                Some(goods.get(&Good::Food).copied().unwrap_or(0))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn delayed_guests_all_decline_preserves_the_actual_gentleman_action_end() {
    for self_play in [false, true] {
        let mut game = fixture(&[CardId::Gentleman]);
        finish_other_families(&mut game);
        if !self_play {
            until_card_choice(&mut game, 0, 0, "occupation");
            choose_card(&mut game, 0, "occupation", CardId::Gentleman);
            game.state.current_player = Some(0);
        } else {
            game.state.players[0].workers[1] = Some("fixture-finished".into());
        }
        add_guest(&mut game, 2);
        if self_play {
            until_card_choice(&mut game, 0, 0, "occupation");
            let choice = game
                .card_choices_for_card_at(0, "occupation", CardId::Gentleman)
                .into_iter()
                .next()
                .unwrap();
            apply(&mut game, choice);
        } else {
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 1,
                    space: "forest".into(),
                },
            );
        }
        drive(&mut game, |game| game.delayed_guest_offer().is_some());
        assert_eq!(game.delayed_guest_offer(), Some((2, 0)));
        let root = game.state.pending.as_ref().unwrap().action_event_id;
        assert!(gentleman_food(&game).is_empty());
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|event| {
                    event.stage == Stage::ActionUseEnd
                        && event
                            .operation
                            .as_ref()
                            .is_some_and(|operation| operation.event_id == root)
                })
                .count(),
            0
        );
        let before = game.state.players[0].inventory[&Good::Food];
        decide(&mut game, 2, 0, false);
        assert_eq!(game.state.players[2].guest_workers.len(), 1);
        assert_eq!(
            game.state.players[2].guest_workers[0].use_decision,
            GuestUseDecision::Declined
        );
        drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        let reward = if self_play { 2 } else { 1 };
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            before + reward
        );
        assert_eq!(gentleman_food(&game), vec![reward]);
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|event| {
                    event.stage == Stage::ActionUseEnd
                        && event
                            .operation
                            .as_ref()
                            .is_some_and(|operation| operation.event_id == root)
                })
                .count(),
            1
        );
        assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    }
}

#[test]
fn delayed_guests_decline_does_not_rewrite_magicians_frozen_last_person_fact() {
    let mut game = fixture(&[CardId::Magician]);
    until_card_choice(&mut game, 0, 0, "occupation");
    choose_card(&mut game, 0, "occupation", CardId::Magician);
    finish_other_families(&mut game);
    game.state.current_player = Some(0);
    add_guest(&mut game, 0);
    let food = game.state.players[0].inventory[&Good::Food];
    let grain = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);
    let taken = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "p5_build_room_or_traveling_players")
        .unwrap()
        .accumulation[&Good::Food];
    until_card_choice(&mut game, 0, 1, "p5_build_room_or_traveling_players");
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    drive(&mut game, |game| game.delayed_guest_offer().is_some());
    let frozen: Vec<_> = game
        .state
        .trace
        .iter()
        .filter_map(|event| {
            event
                .action_use
                .as_ref()
                .and_then(|fact| fact.placement)
                .map(|placement| (event.operation.clone(), placement))
        })
        .collect();
    assert!(!frozen.last().unwrap().1.last_person);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + taken);
    decide(&mut game, 0, 0, false);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    for (operation, fact) in frozen {
        assert!(game.state.trace.iter().any(|event| {
            event.operation == operation
                && event
                    .action_use
                    .as_ref()
                    .and_then(|action| action.placement)
                    == Some(fact)
        }));
    }
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + taken);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        grain
    );
}

#[test]
fn delayed_guests_decide_clockwise_and_resume_only_after_the_accepted_placement() {
    let mut game = forest_offer(&[1, 1, 3]);
    assert_eq!(game.delayed_guest_offer(), Some((1, 0)));
    decide(&mut game, 1, 0, false);
    assert_eq!(game.delayed_guest_offer(), None);
    drive(&mut game, |game| game.delayed_guest_offer().is_some());
    assert_eq!(game.delayed_guest_offer(), Some((1, 1)));
    decide(&mut game, 1, 1, true);
    assert_eq!(game.delayed_guest_offer(), None);
    assert_eq!(
        game.state.players[3].guest_workers[0].use_decision,
        GuestUseDecision::Undecided
    );
    assert_eq!(game.state.players[1].guest_workers.len(), 2);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.current_player, Some(1));
    let placement = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::PlaceGuest { player: 1, guest: 1, space }
                if space == "grain_seeds")
        })
        .unwrap();
    apply(&mut game, placement);
    drive(&mut game, |game| game.delayed_guest_offer().is_some());
    assert_eq!(game.delayed_guest_offer(), Some((3, 0)));
    assert_eq!(
        game.state.players[1].guest_workers[0].use_decision,
        GuestUseDecision::Declined
    );
    assert!(game.state.players[1].guest_workers[1].space.is_some());
}

#[test]
fn delayed_guests_without_a_legal_space_only_decline_and_preserve_the_last_snapshot() {
    let mut game = forest_offer(&[1]);
    game.state.spaces.retain(|space| space.id == "forest");
    let snapshot = game.state.round_context.work_movements.clone();
    let work_movements::WorkMovementPhase::Awaiting {
        last_placement: Some(last),
    } = &snapshot
    else {
        panic!("the actual family placement must remain frozen");
    };
    assert_eq!(last.player, 0);
    let expected = Command::ChooseDelayedGuest {
        player: 1,
        guest: 0,
        use_guest: false,
    };
    assert_eq!(game.legal_actions(), vec![expected]);
    let before = game.clone();
    assert!(
        game.apply(
            "no-space-accept",
            Command::ChooseDelayedGuest {
                player: 1,
                guest: 0,
                use_guest: true,
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    decide(&mut game, 1, 0, false);
    assert_eq!(game.state.round_context.work_movements, snapshot);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    assert!(
        !game
            .state
            .trace
            .iter()
            .any(|event| event.stage == Stage::WorkerPlaceBody && event.actor == 1)
    );
}

#[test]
fn delayed_guests_choice_is_private_atomic_retryable_undoable_and_strictly_saved() {
    let mut premature = fixture(&[]);
    add_guest(&mut premature, 1);
    let before = premature.clone();
    assert!(
        premature
            .apply(
                "premature",
                Command::ChooseDelayedGuest {
                    player: 1,
                    guest: 0,
                    use_guest: true,
                }
            )
            .is_err()
    );
    assert_eq!(premature, before);
    let mut game = forest_offer(&[1]);
    assert_eq!(game.decision_player(), Some(1));
    let choices = game.legal_actions_for(1).unwrap();
    assert_eq!(choices.len(), 2);
    assert!(choices.iter().all(|command| matches!(
        command,
        Command::ChooseDelayedGuest {
            player: 1,
            guest: 0,
            ..
        }
    )));
    for viewer in [0, 2, 3, 4] {
        assert!(game.legal_actions_for(viewer).unwrap().is_empty());
    }
    for command in [
        Command::ChooseDelayedGuest {
            player: 0,
            guest: 0,
            use_guest: false,
        },
        Command::ChooseDelayedGuest {
            player: 1,
            guest: 1,
            use_guest: false,
        },
        Command::Advance,
    ] {
        let before = game.clone();
        assert!(game.apply("invalid-offer", command).is_err());
        assert_eq!(game, before);
    }
    let before = game.clone();
    let choice = Command::ChooseDelayedGuest {
        player: 1,
        guest: 0,
        use_guest: false,
    };
    let accepted = game.apply("guest-decision", choice.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("guest-decision", choice).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(restored, game);
    assert_eq!(
        restored.state.players[1].guest_workers[0].use_decision,
        GuestUseDecision::Declined
    );
    apply(&mut restored, Command::Undo { player: 1 });
    assert_eq!(restored.state, before.state);
    assert_eq!(restored.record(), before.record());
    assert_eq!(restored.delayed_guest_offer(), Some((1, 0)));
    let choice = Command::ChooseDelayedGuest {
        player: 1,
        guest: 0,
        use_guest: true,
    };
    assert_eq!(
        serde_json::from_value::<Command>(serde_json::to_value(&choice).unwrap()).unwrap(),
        choice
    );
    for wire in [
        serde_json::json!({"type":"choose_delayed_guest","player":1,"guest":0}),
        serde_json::json!({"type":"choose_delayed_guest","player":1,"guest":0,"use_guest":true,"extra":true}),
    ] {
        assert!(serde_json::from_value::<Command>(wire).is_err());
    }
}
