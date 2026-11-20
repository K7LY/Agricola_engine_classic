use super::*;

fn helpers() -> CardId {
    CardId::try_from(108082).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("hired-helpers-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn active() -> Game {
    active_with(&[])
}
fn active_with(extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hand = vec![helpers(), CardId::Magician, CardId::Robber];
    hand.extend_from_slice(extra);
    game.state.card_table =
        CardTable::new([hand, vec![CardId::Ratcatcher], vec![], vec![], vec![]]).unwrap();
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            helpers(),
            &goods(&[(Good::Food, 1)]),
            CostChoice::Resources,
            game.card_play_conditions(0, None),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(ready, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    game
}
#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..180 {
        if stop(game) {
            return;
        }
        let command = game
            .timing_observation()
            .map(|t| {
                t.choices
                    .iter()
                    .find(|c| c.execution == abilities::Execution::Mandatory)
                    .map_or(Command::FinishTiming { player: t.player }, |c| {
                        Command::ChooseEffect {
                            player: t.player,
                            key: c.key,
                        }
                    })
            })
            .unwrap_or_else(|| game.recommend().unwrap());
        apply(game, command);
    }
    panic!(
        "bounded helpers operation: pending={:?}",
        game.state.pending
    );
}
fn finish(game: &mut Game) {
    until(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
fn owner_turn(game: &mut Game, round: u8) {
    for _ in 0..1000 {
        assert!(
            game.state.round <= round,
            "owner turn passed round {round}: now {}",
            game.state.round
        );
        if game.state.round == round
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            return;
        }
        let legal = game.legal_actions();
        let command=legal.iter().find(|c|matches!(c,Command::Place { player,space,.. } if *player!=0
            && !["starting_player","forest","p5_build_room_or_traveling_players","occupation","p5_occupation_or_family_growth"].contains(&space.as_str())))
            .cloned().or_else(||legal.iter().find(|c|matches!(c,Command::FinishAction { .. })).cloned())
            .unwrap_or_else(||game.recommend().unwrap());
        apply(game, command);
    }
    panic!("bounded helpers owner turn in round {round}");
}
fn place(game: &mut Game, worker: usize, space: &str) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
}
fn activate_extra(game: &mut Game, card: CardId) {
    activate_extra_at(game, 0, card);
}
fn activate_extra_at(game: &mut Game, player: usize, card: CardId) {
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &goods(&[(Good::Food, 10), (Good::Wood, 10)]),
            CostChoice::Resources,
            game.card_play_conditions(
                player,
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
            ),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(player);
    game.state
        .card_table
        .commit_play_with_farm(ready, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}
#[test]
fn g_hired_helpers_printed_contract() {
    let card = cards::card(helpers()).unwrap();
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Food, 1)])
        }
    );
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.play_disposition, cards::PlayDisposition::Keep);
}
#[test]
fn g_hired_helpers_start_turn_guest_is_ordinary_but_must_place_first() {
    let mut game = active();
    apply(
        &mut game,
        Command::ActivateTemporaryGuest {
            player: 0,
            card: helpers(),
            animal: None,
        },
    );
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert!(!game.worker_availability(0, 0).unwrap().is_available());
    assert!(!game.worker_availability(0, 1).unwrap().is_available());
    assert!(
        game.legal_actions()
            .iter()
            .any(|c| matches!(c, Command::PlaceGuest { guest: 0, .. }))
    );
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|c| matches!(c, Command::Place { player: 0, .. }))
    );
}

#[test]
fn g_hired_helpers_actual_guest_placement_creates_next_round_debt_and_consecutive_ban() {
    let mut game = active();
    apply(
        &mut game,
        Command::ActivateTemporaryGuest {
            player: 0,
            card: helpers(),
            animal: None,
        },
    );
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "forest".into(),
        },
    );
    finish(&mut game);
    owner_turn(&mut game, 1);
    place(&mut game, 0, "starting_player");
    finish(&mut game);
    owner_turn(&mut game, 1);
    place(&mut game, 1, "p5_build_room_or_traveling_players");
    finish(&mut game);
    owner_turn(&mut game, 2);
    assert!(game.hired_guest_debt(0).is_some());
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ActivateTemporaryGuest { card,.. } if *card==helpers()))
    );
    place(&mut game, 0, "forest");
    finish(&mut game);
    assert!(
        matches!(game.worker_availability(0,1).unwrap(),worker_availability::WorkerAvailability::CardRestricted { source } if source.card==helpers())
    );
    assert!(!game.has_work_turn_opportunity(0));
}

#[test]
fn g_hired_helpers_card_placement_creates_next_round_debt_and_consecutive_ban() {
    let mut game = active_with(&[CardId::FamilySingers]);
    activate_extra(&mut game, CardId::FamilySingers);
    apply(
        &mut game,
        Command::ActivateTemporaryGuest {
            player: 0,
            card: helpers(),
            animal: None,
        },
    );
    let placement = Command::PlacePersonOnCard {
        player: 0,
        worker: WorkerRef::Guest { index: 0 },
        card: CardId::FamilySingers,
    };
    assert!(game.legal_actions().contains(&placement));
    apply(&mut game, placement);
    finish(&mut game);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(event.result,
        Some(LifecycleResult::CardWorkerPlacement {
            source, person: WorkerIdentity::Guest { index: 0, .. }, ..
        }) if source.user() == 0 && source.card() == CardId::FamilySingers))
    );
    owner_turn(&mut game, 1);
    place(&mut game, 0, "starting_player");
    finish(&mut game);
    owner_turn(&mut game, 1);
    place(&mut game, 1, "forest");
    finish(&mut game);
    owner_turn(&mut game, 2);
    assert!(game.hired_guest_debt(0).is_some());
    assert!(!game.legal_actions().iter().any(|command| matches!(command,
        Command::ActivateTemporaryGuest { card, .. } if *card == helpers())));
    place(&mut game, 0, "forest");
    finish(&mut game);
    assert!(matches!(game.worker_availability(0, 1).unwrap(),
        worker_availability::WorkerAvailability::CardRestricted { source } if source.card == helpers()));
    assert!(!game.has_work_turn_opportunity(0));
}

#[test]
fn g_hired_helpers_placed_guest_keeps_debt_after_card_return() {
    let mut game = active_with(&[CardId::FishingRod, CardId::MadonnaStatue]);
    activate_extra(&mut game, CardId::FishingRod);
    apply(
        &mut game,
        Command::ActivateTemporaryGuest {
            player: 0,
            card: helpers(),
            animal: None,
        },
    );
    assert!(!game.legal_actions().iter().any(|command| matches!(
        command,
        Command::Place { player: 0, .. } | Command::ChooseCard { player: 0, .. }
    )));
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "starting_player".into(),
        },
    );
    let returned = Command::ChooseCard {
        player: 0,
        card: CardId::MadonnaStatue,
        cost: CostChoice::ReturnImprovements {
            cards: vec![CardId::FishingRod, helpers()],
        },
    };
    until(&mut game, |game| game.legal_actions().contains(&returned));
    apply(&mut game, returned);
    finish(&mut game);
    assert!(game.state.card_table.rule_source(0, helpers()).is_none());
    owner_turn(&mut game, 1);
    place(&mut game, 0, "forest");
    finish(&mut game);
    owner_turn(&mut game, 1);
    place(&mut game, 1, "p5_build_room_or_traveling_players");
    finish(&mut game);
    owner_turn(&mut game, 2);
    assert!(game.hired_guest_debt(0).is_some());
    place(&mut game, 0, "forest");
    finish(&mut game);
    assert!(!game.worker_availability(0, 1).unwrap().is_available());
}

#[test]
fn g_hired_helpers_commitment_defers_magician_and_requires_the_next_guest_turn() {
    let mut game = active();
    activate_extra(&mut game, CardId::Magician);
    place(&mut game, 0, "forest");
    finish(&mut game);
    owner_turn(&mut game, 1);
    place(&mut game, 1, "p5_build_room_or_traveling_players");
    let commitment = Command::CommitTemporaryGuest {
        player: 0,
        card: helpers(),
    };
    until(&mut game, |g| g.legal_actions().contains(&commitment));
    let before = game.clone();
    let receipt = game.apply("commit-loan", commitment.clone()).unwrap();
    assert_eq!(game.apply("commit-loan", commitment).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert!(game.has_qualified_person(0));
    assert!(game.has_committed_temporary_guest(0));
    owner_turn(&mut game, 1);
    assert!(
        !game
            .legal_actions()
            .contains(&Command::PassOptionalGuestTurn { player: 0 })
    );
    apply(
        &mut game,
        Command::ActivateTemporaryGuest {
            player: 0,
            card: helpers(),
            animal: None,
        },
    );
    assert!(!game.has_committed_temporary_guest(0));
    let mut undone = before;
    apply(&mut undone, Command::Undo { player: 0 });
    assert!(undone.state.players[0].workers[1].is_none());
}

#[test]
fn g_hired_helpers_taken_last_person_bonus_closes_the_loan_opportunity() {
    let mut game = active();
    activate_extra(&mut game, CardId::Magician);
    place(&mut game, 0, "forest");
    finish(&mut game);
    owner_turn(&mut game, 1);
    place(&mut game, 1, "p5_build_room_or_traveling_players");
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert!(!game.has_work_turn_opportunity(0));
    let before = game.clone();
    assert!(
        game.apply(
            "late-hired-guest",
            Command::ActivateTemporaryGuest {
                player: 0,
                card: helpers(),
                animal: None
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn g_hired_helpers_round_fourteen_and_wrong_payload_are_rejected_atomically() {
    let mut game = active();
    for (player, animal) in [(1, None), (0, Some(Good::Sheep))] {
        let before = game.clone();
        assert!(
            game.apply(
                "bad-hired-guest",
                Command::ActivateTemporaryGuest {
                    player,
                    card: helpers(),
                    animal
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
    game.state.round = 14;
    let before = game.clone();
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ActivateTemporaryGuest { card,.. } if *card==helpers()))
    );
    assert!(
        game.apply(
            "fourteen-hired-guest",
            Command::ActivateTemporaryGuest {
                player: 0,
                card: helpers(),
                animal: None
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn g_hired_helpers_robber_skip_preserves_the_guest_and_same_turn_priority() {
    let mut game = active();
    activate_extra(&mut game, CardId::Robber);
    apply(
        &mut game,
        Command::ActivateTemporaryGuest {
            player: 0,
            card: helpers(),
            animal: None,
        },
    );
    let skip = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::SkipWorkTurn {
                    good: Good::Food,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, skip);
    finish(&mut game);
    owner_turn(&mut game, 1);
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert!(!game.worker_availability(0, 0).unwrap().is_available());
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "forest".into(),
        },
    );
    finish(&mut game);
    assert!(game.worker_availability(0, 0).unwrap().is_available());
}

#[test]
fn g_hired_helpers_normal_eg_deal_real_loan_debt_save_retry_undo_and_public_record() {
    let decks = vec![cards::Deck::E, cards::Deck::G];
    let seed = (0..1000)
        .find(|&s| {
            setup::deal_cards_from_pool(s, &decks, None).unwrap().hands[0].contains(&helpers())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    place(&mut game, 0, "starting_player");
    let play = Command::ChooseCard {
        player: 0,
        card: helpers(),
        cost: CostChoice::Resources,
    };
    until(&mut game, |g| g.legal_actions().contains(&play));
    apply(&mut game, play);
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    owner_turn(&mut game, 1);
    place(&mut game, 1, "forest");
    let commit = Command::CommitTemporaryGuest {
        player: 0,
        card: helpers(),
    };
    until(&mut game, |g| g.legal_actions().contains(&commit));
    apply(&mut game, commit);
    finish(&mut game);
    owner_turn(&mut game, 1);
    assert!(game.has_committed_temporary_guest(0));
    assert!(game.has_qualified_person(0));
    let before = game.state.clone();
    let loan = Command::ActivateTemporaryGuest {
        player: 0,
        card: helpers(),
        animal: None,
    };
    let receipt = game.apply("normal-hired-loan", loan.clone()).unwrap();
    assert_eq!(game.apply("normal-hired-loan", loan).unwrap(), receipt);
    assert_eq!(game.state.players[0].workers.len(), 2);
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state, before);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for g in [&mut game, &mut restored] {
        apply(
            g,
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: "p5_build_room_or_traveling_players".into(),
            },
        );
        finish(g);
        owner_turn(g, 2);
        assert!(g.hired_guest_debt(0).is_some());
        place(g, 0, "forest");
        finish(g);
        assert!(!g.worker_availability(0, 1).unwrap().is_available());
    }
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn g_hired_helpers_ratcatcher_overlap_at_three_families_and_addition_at_four() {
    for family in [3, 4] {
        let mut game = active();
        game.state.round = 9;
        game.state.players[0].workers = vec![None; family];
        activate_extra_at(&mut game, 1, CardId::Ratcatcher);
        apply(
            &mut game,
            Command::ActivateTemporaryGuest {
                player: 0,
                card: helpers(),
                animal: None,
            },
        );
        apply(
            &mut game,
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: "forest".into(),
            },
        );
        finish(&mut game);
        for worker in 0..family {
            owner_turn(&mut game, 9);
            let command = game
                .legal_actions()
                .into_iter()
                .find(|c| matches!(c,Command::Place { player:0,worker:w,.. } if *w==worker))
                .unwrap();
            apply(&mut game, command);
            finish(&mut game);
        }
        owner_turn(&mut game, 10);
        assert!(game.hired_guest_debt(0).is_some());
        for worker in [0, 1] {
            let command = game
                .legal_actions()
                .into_iter()
                .find(|c| matches!(c,Command::Place { player:0,worker:w,.. } if *w==worker))
                .unwrap();
            apply(&mut game, command);
            finish(&mut game);
            if worker == 0 {
                owner_turn(&mut game, 10);
            }
        }
        assert!(!game.has_work_turn_opportunity(0), "family count {family}");
        assert_eq!(
            game.state.players[0]
                .workers
                .iter()
                .filter(|p| p.is_some())
                .count(),
            2
        );
    }
}

#[test]
fn g_hired_helpers_cannot_create_a_guest_on_a_family_only_early_visit() {
    let mut game = active();
    game.state
        .round_context
        .early_work_turns
        .push_back(early_work_turns::EarlyWorkTurn::Taster { player: 0 });
    let before = game.clone();
    let loan = Command::ActivateTemporaryGuest {
        player: 0,
        card: helpers(),
        animal: None,
    };
    assert!(!game.legal_actions().contains(&loan));
    assert!(game.apply("early-hired-guest", loan).is_err());
    assert_eq!(game, before);
    place(&mut game, 0, "forest");
    finish(&mut game);
    owner_turn(&mut game, 1);
    assert!(
        game.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ActivateTemporaryGuest { card,.. } if *card==helpers()))
    );
}
