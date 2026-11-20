//! Classic Z family and delayed placement contracts.
use super::*;

#[test]
fn z_family_turn_keg_and_gentleman_definitions_execute() {
    let keg = cards::card(CardId::try_from(103314).unwrap()).expect("Keg must execute");
    assert_eq!(keg.kind, cards::CardKind::MinorImprovement);
    assert_eq!(
        keg.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1)])
        }
    );
    assert_eq!(keg.play_disposition, cards::PlayDisposition::PassLeft);
    assert_eq!(keg.prerequisite, cards::Prerequisite::None);
    assert_eq!(keg.printed_points, 0);
    assert_eq!(cards::metadata(keg.id).deck, Some(Deck::Z));
    let gentleman = cards::card(CardId::try_from(103326).unwrap()).expect("Gentleman must execute");
    assert_eq!(gentleman.kind, cards::CardKind::Occupation);
    assert_eq!(gentleman.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(gentleman.prerequisite, cards::Prerequisite::None);
    assert_eq!(gentleman.printed_points, 0);
    assert_eq!(cards::metadata(gentleman.id).deck, Some(Deck::Z));
    assert_eq!(cards::metadata(gentleman.id).min_players, Some(4));
}

pub(super) fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("z-family-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
pub(super) fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if stop(game) {
            return;
        }
        let command = if let Some((player, guest)) = game.delayed_guest_offer() {
            Command::ChooseDelayedGuest {
                player,
                guest,
                use_guest: game.delayed_guest_can_place(player, guest),
            }
        } else if let Some(window) = game.timing_observation() {
            if let Some(choice) = window
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
            {
                Command::ChooseEffect {
                    player: window.player,
                    key: choice.key,
                }
            } else {
                Command::FinishTiming {
                    player: window.player,
                }
            }
        } else {
            Command::Advance
        };
        apply(game, command);
    }
    panic!("Z family boundary did not resolve");
}
pub(super) fn fixture(ids: &[CardId]) -> Game {
    let mut game = Game::new(37, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = ids.to_vec();
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    game
}
pub(super) fn until_card_choice(game: &mut Game, player: usize, worker: usize, space: &str) {
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
    drive(game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
}
pub(super) fn choose_card(game: &mut Game, player: usize, space: &str, card: CardId) {
    let command = game
        .card_choices_for_card_at(player, space, card)
        .into_iter()
        .next()
        .expect("legal printed card fee");
    apply(game, command);
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}
#[test]
fn z_family_turn_keg_passes_immediately_and_keeps_its_payers_round_guest() {
    let keg = CardId::try_from(103314).unwrap();
    let mut game = fixture(&[keg]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    // Focus only the printed play and its deferred worker, after a real wood receipt.
    game.state.current_player = Some(0);
    until_card_choice(&mut game, 0, 1, "starting_player");
    choose_card(&mut game, 0, "starting_player", keg);
    assert!(game.state.card_table.hand(1).unwrap().contains(&keg));
    assert!(!game.state.card_table.owned(0).unwrap().contains(&keg));
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert_eq!(game.state.players[0].guest_workers[0].round, 1);
    assert!(
        !game.guest_availability(0, 0).unwrap().is_available(),
        "other players still have ordinary people"
    );
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some("fixture-finished".into()));
    }
    game.state.players[1].workers[0] = None;
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, |g| g.delayed_guest_offer().is_some());
    assert_eq!(game.delayed_guest_offer(), Some((0, 0)));
    apply(
        &mut game,
        Command::ChooseDelayedGuest {
            player: 0,
            guest: 0,
            use_guest: true,
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert_eq!(game.state.players[0].workers.len(), 2);
}
#[test]
fn z_family_turn_gentleman_played_with_the_final_person_receives_two_food() {
    let gentleman = CardId::try_from(103326).unwrap();
    let mut game = fixture(&[gentleman]);
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some("fixture-finished".into()));
    }
    game.state.players[0].workers[1] = Some("fixture-finished".into());
    let before = game.state.players[0].inventory[&Good::Food];
    until_card_choice(&mut game, 0, 0, "occupation");
    choose_card(&mut game, 0, "occupation", gentleman);
    assert_eq!(game.state.players[0].inventory[&Good::Food], before + 2);
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
}

#[test]
fn z_family_turn_gentleman_earlier_play_receives_one_food_only_on_final_action() {
    let gentleman = CardId::Gentleman;
    let mut game = fixture(&[gentleman]);
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some("fixture-finished".into()));
    }
    let before = game.state.players[0].inventory[&Good::Food];
    until_card_choice(&mut game, 0, 0, "occupation");
    choose_card(&mut game, 0, "occupation", gentleman);
    assert_eq!(game.state.players[0].inventory[&Good::Food], before);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "forest".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], before + 1);
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|entry| entry.boundary.is_none())
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                if source.card() == gentleman =>
            {
                Some(goods.clone())
            }
            _ => None,
        })
        .collect();
    assert!(
        receipts
            .iter()
            .all(|goods| goods.get(&Good::Food) == Some(&1))
    );
}
#[test]
fn z_family_turn_keg_waits_for_ordinary_guest_and_reed_resident() {
    let mut game = fixture(&[CardId::ReedHut]);
    game.state.players[0].inventory = goods(&[(Good::Reed, 4), (Good::Wood, 1), (Good::Food, 2)]);
    let ready = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::ReedHut,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &ready.quote().pay).unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
    game.state.players[0].reed_hut_resident = Some(ReedHutResident {
        activation_event_id: activation,
        space: None,
    });
    game.state.players[0].guest_workers = vec![
        GuestWorker {
            use_decision: crate::worker_availability::GuestUseDecision::Accepted,
            round: 1,
            space: None,
            timing: worker_availability::GuestPlacementTiming::Ordinary,
        },
        GuestWorker {
            use_decision: crate::worker_availability::GuestUseDecision::Accepted,
            round: 1,
            space: None,
            timing: worker_availability::GuestPlacementTiming::AfterOrdinaryPeople,
        },
    ];
    for player in &mut game.state.players {
        player.workers.fill(Some("fixture-finished".into()));
    }
    assert!(!game.guest_availability(0, 1).unwrap().is_available());
    assert!(
        !game
            .person_availability(0, WorkerRef::ReedHut)
            .unwrap()
            .is_available()
    );
    game.state.players[0].guest_workers[0].space = Some("fishing".into());
    assert!(
        game.person_availability(0, WorkerRef::ReedHut)
            .unwrap()
            .is_available()
    );
    assert!(!game.guest_availability(0, 1).unwrap().is_available());
    game.state.players[0]
        .reed_hut_resident
        .as_mut()
        .unwrap()
        .space = Some("day_laborer".into());
    assert!(game.guest_availability(0, 1).unwrap().is_available());
}
fn normal_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..800 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let preferred = if let Some(command) = actions.iter().find(|command| {
            matches!(
                command,
                Command::ChooseDelayedGuest {
                    use_guest: true,
                    ..
                }
            )
        }) {
            Some(command.clone())
        } else if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            [
                "p5_wood_4",
                "p5_clay_3",
                "reed_bank",
                "clay_pit",
                "fishing",
                "day_laborer",
                "p5_reed_stone_wood",
                "forest",
            ]
            .iter()
            .find_map(|space| {
                actions
                    .iter()
                    .find(|c| matches!(c,Command::Place{space:s,..} if s==space))
            })
            .cloned()
        } else {
            actions
                .iter()
                .find(|c| {
                    matches!(
                        c,
                        Command::FinishTiming { .. }
                            | Command::FinishAction { .. }
                            | Command::Advance
                    )
                })
                .cloned()
        };
        let command = preferred
            .or_else(|| game.recommend())
            .expect("normal Z continuation");
        apply(game, command);
    }
    panic!("normal Z path exceeded its bounded two rounds");
}
#[test]
fn z_family_turn_normal_deal_keg_save_retry_undo_and_public_record() {
    let mut game = (0..1024)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E, Deck::I, Deck::K, Deck::Z]).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Keg)
                .then_some(game)
        })
        .expect("bounded normal deck seed with Keg");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    normal_until(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    until_card_choice(&mut game, 0, 1, "starting_player");
    choose_card(&mut game, 0, "starting_player", CardId::Keg);
    normal_until(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
            && g.guest_availability(0, 0).unwrap().is_available()
    });
    assert!(
        game.active_work_movement_window().is_none(),
        "Keg precedes movement"
    );
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c, Command::PlaceGuest { .. }))
        .expect("normal guest action");
    let before = game.clone();
    let accepted = game.apply("keg-guest", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("keg-guest", command.clone()).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(
        serde_json::to_value(&restored.state.players[0].guest_workers[0]).unwrap()["timing"],
        "after_ordinary_people"
    );
    for invalid in [
        r#"{"use_decision":"accepted","round":1,"space":null}"#,
        r#"{"timing":"future","use_decision":"accepted","round":1,"space":null}"#,
        r#"{"timing":"after_ordinary_people","use_decision":"undecided","round":1,"space":null,"family":true}"#,
    ] {
        assert!(serde_json::from_str::<GuestWorker>(invalid).is_err());
    }
    for current in [&mut game, &mut restored] {
        normal_until(current, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
    }
    assert_eq!(game, restored);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before.state);
    assert_eq!(restored.record(), before.record());
    restored.validate().unwrap();
    assert!(
        restored.record().replay().unwrap().game().state == restored.state,
        "Undo restores the prior public decision"
    );
    game.validate().unwrap();
    normal_until(&mut game, |g| {
        g.state.round == 2
            && g.state.phase == Phase::Work
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    let replay = game.record().replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "public replay reaches the next ordinary decision"
    );
}

#[test]
fn z_family_turn_gentleman_rewards_the_keg_guest_after_the_last_family() {
    let mut game = fixture(&[CardId::Gentleman]);
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some("fixture-finished".into()));
    }
    until_card_choice(&mut game, 0, 0, "occupation");
    choose_card(&mut game, 0, "occupation", CardId::Gentleman);
    game.state.players[0].guest_workers.push(GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Undecided,
        timing: worker_availability::GuestPlacementTiming::AfterOrdinaryPeople,
        round: 1,
        space: None,
    });
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "forest".into(),
        },
    );
    drive(&mut game, |g| g.delayed_guest_offer().is_some());
    assert_eq!(game.state.players[0].inventory[&Good::Food], food);
    assert_eq!(game.delayed_guest_offer(), Some((0, 0)));
    apply(
        &mut game,
        Command::ChooseDelayedGuest {
            player: 0,
            guest: 0,
            use_guest: true,
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 1);
    assert_eq!(game.state.players[0].workers.len(), 2);
}

#[test]
fn z_family_turn_waiting_keg_guest_prevents_magicians_last_person_bonus() {
    let mut game = fixture(&[CardId::Magician]);
    until_card_choice(&mut game, 0, 0, "occupation");
    choose_card(&mut game, 0, "occupation", CardId::Magician);
    game.state.players[0].guest_workers.push(GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Undecided,
        timing: worker_availability::GuestPlacementTiming::AfterOrdinaryPeople,
        round: 1,
        space: None,
    });
    game.state.current_player = Some(0);
    assert!(!game.guest_availability(0, 0).unwrap().is_available());
    assert!(game.worker_availability(1, 0).unwrap().is_available());
    let food = game.state.players[0].inventory[&Good::Food];
    let grain = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);
    let space_food = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "p5_build_room_or_traveling_players")
        .unwrap()
        .accumulation[&Good::Food];
    until_card_choice(&mut game, 0, 1, "p5_build_room_or_traveling_players");
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let placement = game
        .state
        .trace
        .iter()
        .filter_map(|event| event.action_use.as_ref())
        .filter_map(|fact| fact.placement)
        .next_back()
        .unwrap();
    assert!(!placement.last_person);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        food + space_food
    );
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
fn z_family_turn_gentleman_played_through_writing_desk_on_final_action_gets_two_food() {
    let mut game = fixture(&[
        CardId::Woodcutter,
        CardId::ClayMixer,
        CardId::WritingDesk,
        CardId::Cook,
        CardId::Gentleman,
    ]);
    game.state.players[0].inventory = goods(&[(Good::Wood, 3), (Good::Food, 20)]);
    for card in [CardId::Woodcutter, CardId::ClayMixer, CardId::WritingDesk] {
        let occupation_fee =
            (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
        let ready = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, occupation_fee),
                game.state.round,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        let farm = game.card_farm_facts(0);
        game.state
            .card_table
            .commit_play_with_farm(ready, activation, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    game.state.players[0].workers[1] = Some("fixture-finished".into());
    for player in &mut game.state.players[1..] {
        player.workers.fill(Some("fixture-finished".into()));
    }
    let food = game.state.players[0].inventory[&Good::Food];
    until_card_choice(&mut game, 0, 0, "occupation");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Cook,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|window| {
            window
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WritingDesk)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::WritingDesk)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    drive(&mut game, |game| {
        game.legal_actions().contains(&Command::ChooseCard {
            player: 0,
            card: CardId::Gentleman,
            cost: CostChoice::Resources,
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Gentleman,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|entry| entry.boundary.is_none())
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                if source.card() == CardId::Gentleman =>
            {
                Some(goods)
            }
            _ => None,
        })
        .collect();
    assert_eq!(receipts, vec![&goods(&[(Good::Food, 2)])]);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        food - 1 - 2 + 2
    );
}
