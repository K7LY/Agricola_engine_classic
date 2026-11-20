use super::*;

fn mathematician() -> CardId {
    CardId::try_from(108039).unwrap()
}

#[test]
fn g_mathematician_registers_its_printed_replenishment_end_contract() {
    let card = cards::card(mathematician()).expect("Mathematician executes");
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.abilities.len(), 1);
    assert_eq!(card.abilities[0].trigger.boundary, Boundary::End);
    assert_eq!(
        card.abilities[0].trigger.target,
        cards::Target::ReplenishPhase
    );
    assert_eq!(card.abilities[0].limit, cards::Limit::OncePerRound);
}

fn activate(game: &mut Game, owner: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            owner,
            card,
            &goods(&[(Good::Food, 10)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}
fn fixture(round: u8, distributor: bool) -> Game {
    let mut game = Game::new(43, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![mathematician()],
        if distributor {
            vec![CardId::WoodDistributor]
        } else {
            vec![]
        },
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, mathematician());
    if distributor {
        activate(&mut game, 1, CardId::WoodDistributor);
    }
    game.state.round = round;
    game.state.phase = Phase::Replenish;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    for space in &mut game.state.spaces {
        space.accumulation.clear();
    }
    for (space, good, amount) in [
        ("forest", Good::Wood, 3),
        ("p5_wood_4", Good::Wood, 3),
        ("clay_pit", Good::Clay, 2),
        ("p5_clay_3", Good::Clay, 2),
    ] {
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == space)
            .unwrap()
            .accumulation = goods(&[(good, amount)]);
    }
    game
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-math-{}", game.ledger.len()), command)
        .unwrap();
}
fn enter(game: &mut Game, target: &str, boundary: Boundary) {
    let operation = game
        .operation(target, Some(game.state.round_context.round_id))
        .unwrap();
    let event = rounds::LifecycleEvent {
        action_cause: None,
        operation,
        boundary: Some(boundary),
        round: game.state.round,
        actor: None,
        subject: None,
        result: None,
    };
    game.enter_timing(rule_actions::TimingContext::from_lifecycle(&event).unwrap())
        .unwrap();
}
fn offer(game: &Game) -> (usize, abilities::BoundaryKey) {
    let timing = game
        .timing_observation()
        .expect("matching resources offered");
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == mathematician())
        .unwrap();
    assert_eq!(timing.operation.target, "replenish-phase");
    (timing.player, choice.key)
}
fn choose(game: &Game, space: &str) -> Command {
    let (player, key) = offer(game);
    Command::ChooseEffectOption {
        player,
        key,
        option: EffectOption::ActionSpace {
            space: space.into(),
        },
    }
}
fn drain(game: &mut Game) {
    for _ in 0..100 {
        if game.state.lifecycle.is_empty() {
            return;
        }
        let command = game
            .timing_observation()
            .map_or(Command::Advance, |timing| Command::FinishTiming {
                player: timing.player,
            });
        apply(game, command);
    }
    panic!("short receipt continuation");
}

#[test]
fn g_mathematician_compares_card_accumulation_spaces_and_excludes_incidental_goods() {
    let mut game = fixture(6, false);
    let choices = matched_accumulation::choices(&game.state.spaces, 5);
    assert_eq!(choices.len(), 4);
    for space in &mut game.state.spaces {
        space.accumulation.clear();
    }
    assert!(matched_accumulation::choices(&game.state.spaces, 5).is_empty());
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "p5_reed_stone_wood")
        .unwrap()
        .accumulation = goods(&[(Good::Stone, 3), (Good::Wood, 3)]);
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "forest")
        .unwrap()
        .accumulation = goods(&[(Good::Wood, 3)]);
    assert!(matched_accumulation::choices(&game.state.spaces, 5).is_empty());
    game.state.card_table = CardTable::new([
        vec![mathematician()],
        vec![CardId::MasterForester],
        vec![CardId::ClayDigger],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, mathematician());
    for (owner, card) in [(1, CardId::MasterForester), (2, CardId::ClayDigger)] {
        activate(&mut game, owner, card);
        let event_id = game.state.card_table.activation(card).unwrap().event_id;
        game.create_card_action_space(owner, card, event_id)
            .unwrap();
    }
    for (space, good, amount) in [
        ("master_forester", Good::Wood, 3),
        ("clay_digger", Good::Clay, 2),
        ("clay_pit", Good::Clay, 2),
    ] {
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == space)
            .unwrap()
            .accumulation = goods(&[(good, amount)]);
    }
    let choices = matched_accumulation::choices(&game.state.spaces, 5);
    let pairs: Vec<_> = choices
        .iter()
        .map(|choice| (choice.space.as_str(), choice.good))
        .collect();
    assert_eq!(pairs.len(), 4);
    for pair in [
        ("forest", Good::Wood),
        ("master_forester", Good::Wood),
        ("clay_pit", Good::Clay),
        ("clay_digger", Good::Clay),
    ] {
        assert!(pairs.contains(&pair), "missing {pair:?}");
    }
    for id in ["stone_1", "stone_2"] {
        let mut space = round_space(id);
        space.accumulation = goods(&[(Good::Stone, 1)]);
        game.state.spaces.push(space);
    }
    assert_eq!(
        matched_accumulation::choices(&game.state.spaces, 5).len(),
        6
    );
    assert_eq!(
        matched_accumulation::choices(&game.state.spaces, 4).len(),
        4
    );
    enter(&mut game, "replenish-phase", Boundary::End);
    let command = choose(&game, "master_forester");
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 1)]));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), None);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == "master_forester")
            .unwrap()
            .accumulation
            .get(&Good::Wood),
        Some(&2)
    );
}

#[test]
fn g_mathematician_one_actual_receipt_and_round_allowance_survive_save_retry_undo() {
    let mut game = fixture(6, false);
    enter(&mut game, "replenish-phase", Boundary::End);
    let before = game.state.clone();
    let command = choose(&game, "forest");
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("matching-wood", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("matching-wood", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(saved.apply("matching-wood", command).unwrap(), accepted);
    drain(&mut game);
    drain(&mut saved);
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 1)]));
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == "forest")
            .unwrap()
            .accumulation[&Good::Wood],
        2
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result,
        Some(rounds::LifecycleResult::CardActionSpaceReceipt { source, space, goods, .. })
        if source.card()==mathematician() && space=="forest" && goods==&crate::goods(&[(Good::Wood,1)]))));
    enter(&mut game, "replenish-phase", Boundary::End);
    assert!(game.timing_observation().is_none());
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_mathematician_starts_round_six_and_keeps_boundary_matches_frozen() {
    let mut early = fixture(5, false);
    enter(&mut early, "replenish-phase", Boundary::End);
    assert!(early.timing_observation().is_none());
    let mut game = fixture(6, false);
    enter(&mut game, "replenish-phase", Boundary::End);
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "p5_wood_4")
        .unwrap()
        .accumulation
        .insert(Good::Wood, 10);
    let command = choose(&game, "forest");
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 1)]));
}

#[test]
fn g_mathematician_resolves_before_wood_distributor_and_card_receipt_is_not_an_action() {
    let mut game = fixture(6, true);
    enter(&mut game, "replenish-phase", Boundary::End);
    let command = choose(&game, "forest");
    apply(&mut game, command);
    drain(&mut game);
    let receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary == Some(Boundary::After)
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::CardActionSpaceReceipt { .. })
                )
        })
        .unwrap();
    assert!(receipt.action_cause.is_none());
    enter(&mut game, "work-phase", Boundary::Start);
    assert!(game.timing_observation().is_none());
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == "forest")
            .unwrap()
            .accumulation[&Good::Wood],
        2
    );
}

fn normal_progress(game: &mut Game) {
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
        let legal = game.legal_actions();
        legal.iter().find(|command| matches!(command, Command::Place { player: 0, space, .. }
            if game.state.round == 4 && space == "p5_clay_3"))
            .cloned()
            .or_else(|| legal.iter().find(|command| matches!(command, Command::Place { space, .. }
                if !["occupation", "p5_occupation_or_family_growth", "clay_pit", "p5_clay_3", "starting_player"].contains(&space.as_str()))).cloned())
            .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
    };
    assert!(game.state.round <= 6, "bounded Mathematician integration");
    apply(game, command);
}
fn normal_until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..3000 {
        if ready(game) {
            return;
        }
        normal_progress(game);
    }
    panic!("bounded Mathematician continuation");
}

#[test]
fn g_mathematician_normal_g_deal_actual_replenishment_save_retry_undo_public_record() {
    let seed = (0..200)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&mathematician())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let occupation = Command::ChooseCard {
        player: 0,
        card: mathematician(),
        cost: CostChoice::Resources,
    };
    normal_until(&mut game, |g| g.legal_actions().contains(&occupation));
    apply(&mut game, occupation);
    normal_until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == mathematician())
        })
    });
    assert_eq!(game.state.round, 6);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.round == 6
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::Replenishment { .. })
                ))
    );
    let before = game.state.clone();
    let amount = game.state.players[0]
        .inventory
        .get(&Good::Clay)
        .copied()
        .unwrap_or(0);
    let command = choose(&game, "clay_pit");
    assert!(game.legal_actions().contains(&command));
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("normal-matching-clay", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-matching-clay", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        saved.apply("normal-matching-clay", command).unwrap(),
        accepted
    );
    let ready = |g: &Game| g.state.lifecycle.is_empty() && g.state.pending.is_none();
    normal_until(&mut game, ready);
    normal_until(&mut saved, ready);
    assert_eq!(game, saved);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Clay),
        Some(&(amount + 1))
    );
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|space| space.id == "clay_pit")
            .unwrap()
            .accumulation[&Good::Clay],
        5
    );
    game.validate().unwrap();
    let record = game.record();
    assert!(
        !serde_json::to_string(&record)
            .unwrap()
            .contains("activation_event_id")
    );
    assert_eq!(record.replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
