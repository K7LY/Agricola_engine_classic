use super::*;
#[test]
fn g_chronicle_printed_contract_and_source_marking() {
    let id = CardId::try_from(108068).unwrap();
    let definition = cards::card(id).expect("Chronicle executes");
    assert_eq!(
        definition.cost,
        cards::CardCost::ResourceAlternatives {
            options: vec![goods(&[(Good::Wood, 2)]), goods(&[(Good::Clay, 2)])]
        }
    );
    assert_eq!(
        definition.prerequisite,
        cards::Prerequisite::Occupations { minimum: 1 }
    );
    assert_eq!(definition.printed_points, 0);
    assert_eq!(definition.play_disposition, cards::PlayDisposition::Keep);
    assert!(!cards::on_play(id, 1).unwrap().is_empty());
    assert_eq!(definition.abilities.len(), 1);
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("chronicle-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let next = actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["clay_pit", "fishing", "traveling_players", "day_laborer", "reed_bank", "grain_seeds", "plow_field", "p5_reed_stone_wood", "p5_wood_4", "p5_animals", "p5_build_room_or_traveling_players"].contains(&space.as_str()))).cloned())
            .or_else(|| game.recommend()).expect("Chronicle game progresses");
        apply(game, next);
    }
    panic!("Chronicle boundary did not appear");
}
fn ready(game: &Game, player: usize) -> bool {
    game.state.current_player == Some(player)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
fn place(game: &mut Game, player: usize, worker: usize, space: &str) {
    assert!(ready(game, player));
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
}
fn choose(game: &mut Game, player: usize, card: CardId, cost: CostChoice) {
    let command = Command::ChooseCard { player, card, cost };
    drive(game, |game| game.legal_actions().contains(&command));
    apply(game, command);
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}
fn marked_fixture() -> Game {
    let seed = (0..32)
        .find(|&seed| shuffled_round_order(seed)[0] == "major_or_minor")
        .unwrap();
    let mut game = Game::new(seed, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Chronicle, CardId::Academic],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Clay, 2)]);
    game.state.players[1].inventory = goods(&[(Good::Clay, 10), (Good::Stone, 1)]);
    place(&mut game, 0, 0, "occupation");
    choose(&mut game, 0, CardId::Academic, CostChoice::Resources);
    drive(&mut game, |game| ready(game, 1));
    place(&mut game, 1, 0, "major_or_minor");
    choose(&mut game, 1, CardId::ClayOven, CostChoice::Resources);
    drive(&mut game, |game| ready(game, 0));
    place(&mut game, 0, 1, "starting_player");
    choose(
        &mut game,
        0,
        CardId::Chronicle,
        CostChoice::ResourceAlternative {
            goods: goods(&[(Good::Wood, 2)]),
        },
    );
    game
}
#[test]
fn g_chronicle_marks_actual_remaining_majors_and_does_not_replenish_returned_marker() {
    let mut game = marked_fixture();
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::Chronicle)
        .unwrap()
        .physical();
    let markers = game.major_food_marker_observations();
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0].improvements.len(), 9);
    assert!(!markers[0].improvements.contains(&CardId::ClayOven));
    assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && event.operation.target == "card-stock" && matches!(&event.result, Some(LifecycleResult::MajorFoodMarkers { source: actual, improvements }) if actual.event_id == source.activation_event_id && improvements.len() == 9 && !improvements.contains(&CardId::ClayOven))));
    drive(&mut game, |game| game.state.round == 2 && ready(game, 0));
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    place(&mut game, 0, 0, "major_or_minor");
    choose(&mut game, 0, CardId::Fireplace2, CostChoice::Resources);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food_before + 1
    );
    assert!(!game.chronicle_marker_available(source, CardId::Fireplace2));
    drive(&mut game, |game| game.state.round == 3 && ready(game, 0));
    place(&mut game, 0, 0, "major_or_minor");
    choose(
        &mut game,
        0,
        CardId::CookingHearth4,
        CostChoice::ReturnImprovement {
            card: CardId::Fireplace2,
        },
    );
    assert!(
        game.state
            .card_table
            .major_supply()
            .contains(&CardId::Fireplace2)
    );
    assert!(!game.chronicle_marker_available(source, CardId::Fireplace2));
    drive(&mut game, |game| game.state.round == 4 && ready(game, 0));
    place(&mut game, 0, 0, "forest");
    drive(&mut game, |game| ready(game, 1));
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let other_food_before = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    place(&mut game, 1, 0, "major_or_minor");
    choose(&mut game, 1, CardId::Fireplace3, CostChoice::Resources);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food_before + 1
    );
    assert_eq!(
        game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        other_food_before
    );
    assert!(!game.chronicle_marker_available(source, CardId::Fireplace3));

    drive(&mut game, |game| game.state.round == 5 && ready(game, 0));
    place(&mut game, 0, 0, "forest");
    drive(&mut game, |game| ready(game, 1));
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    place(&mut game, 1, 0, "major_or_minor");
    choose(&mut game, 1, CardId::Fireplace2, CostChoice::Resources);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food_before
    );
    let received: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source: actual, from: GoodsSource::MajorImprovementMarker { source: marker, .. }, goods: received, .. }) if actual.card() == CardId::Chronicle && *marker == source && received == &goods(&[(Good::Food, 1)]))).collect();
    assert_eq!(received.len(), 3);
    for event in received {
        let Some(LifecycleResult::AbilityReceipt {
            source: actual,
            from: GoodsSource::MajorImprovementMarker { card, .. },
            ..
        }) = &event.result
        else {
            unreachable!()
        };
        assert_eq!(
            event.operation.parent_event_id,
            Some(actual.trigger_event_id)
        );
        assert!(
            game.state
                .card_table
                .successful_plays()
                .any(|play| play.card == *card && play.event_id == actual.trigger_event_id)
        );
    }
}
#[test]
fn g_chronicle_marker_receipt_requires_live_source_and_actual_acquisition() {
    let mut game = marked_fixture();
    drive(&mut game, |game| game.state.round == 2 && ready(game, 0));
    place(&mut game, 0, 0, "major_or_minor");
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Fireplace2,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |game| game.legal_actions().contains(&command));
    apply(&mut game, command);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Chronicle)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Chronicle)
        .unwrap()
        .key;
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::Chronicle)
        .unwrap()
        .physical();
    let receipt = AbilityReceiptSource {
        key,
        source: occupation_sources::RuleSource::Physical { source },
        trigger_event_id: timing.operation.event_id,
    };
    assert!(
        game.validate_chronicle_marker_receipt(
            0,
            &receipt,
            CardId::Fireplace2,
            source,
            &goods(&[(Good::Food, 1)])
        )
        .is_ok()
    );
    assert!(
        game.validate_chronicle_marker_receipt(
            0,
            &receipt,
            CardId::Well,
            source,
            &goods(&[(Good::Food, 1)])
        )
        .is_err()
    );
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    drive(&mut game, |game| {
        matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(rounds::LifecycleEffect::ReceiveAbility {
                from: GoodsSource::MajorImprovementMarker { .. },
                ..
            })
        )
    });
    game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = game.clone();
    assert!(
        game.apply("chronicle-lost-marker-source", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
}
#[test]
fn g_chronicle_normal_hand_paid_play_major_receipt_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..20000)
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0];
            hand.contains(&CardId::Chronicle)
                && hand.contains(&CardId::Academic)
                && shuffled_round_order(seed)[..3]
                    .iter()
                    .any(|space| space == "major_or_minor")
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    place(&mut game, 0, 0, "occupation");
    choose(&mut game, 0, CardId::Academic, CostChoice::Resources);
    drive(&mut game, |game| ready(game, 0));
    place(&mut game, 0, 1, "p5_clay_3");
    drive(&mut game, |game| game.state.round == 2 && ready(game, 0));
    place(&mut game, 0, 0, "forest");
    drive(&mut game, |game| ready(game, 0));
    place(&mut game, 0, 1, "starting_player");
    choose(
        &mut game,
        0,
        CardId::Chronicle,
        CostChoice::ResourceAlternative {
            goods: goods(&[(Good::Wood, 2)]),
        },
    );
    drive(&mut game, |game| game.state.round == 3 && ready(game, 0));
    let before = game.state.clone();
    place(&mut game, 0, 0, "major_or_minor");
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Fireplace2,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |game| game.legal_actions().contains(&command));
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let response = game
        .apply("chronicle-marked-major", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("chronicle-marked-major", command.clone())
            .unwrap(),
        response
    );
    assert_eq!(game, once);
    assert_eq!(
        saved.apply("chronicle-marked-major", command).unwrap(),
        response
    );
    assert_eq!(game, saved);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    drive(&mut saved, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    game.validate().unwrap();
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food_before + 1
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
