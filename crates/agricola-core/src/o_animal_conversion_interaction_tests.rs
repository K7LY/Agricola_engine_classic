use super::*;
use crate::card_animals::CardAnimalHolding;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("o-animal-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn continuation(game: &Game) -> Command {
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
    if let Some(housing) = game.housing_observation() {
        return Command::ChooseHousing {
            player: housing.player,
            plan: housing.recommended,
        };
    }
    game.recommend().unwrap_or(Command::Advance)
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if stop(game) {
            return;
        }
        let command = continuation(game);
        apply(game, command);
    }
    panic!("animal conversion interaction did not reach its boundary");
}

fn settle(game: &mut Game) {
    until(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}

fn fixture(owned: &[CardId], hand: &[CardId]) -> Game {
    let mut game = Game::new(105_023, 0).unwrap();
    let prerequisites = [CardId::Woodcutter, CardId::WellBuilder, CardId::ClayMixer];
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = prerequisites
        .iter()
        .chain(owned)
        .chain(hand)
        .copied()
        .filter(|&card| cards::metadata(card).kind != cards::CardKind::MajorImprovement)
        .collect();
    game.state.card_table = CardTable::new(hands).unwrap();
    game.state.players[0].inventory = goods(&[
        (Good::Food, 30),
        (Good::Wood, 30),
        (Good::Clay, 30),
        (Good::Reed, 30),
        (Good::Stone, 30),
    ]);
    for card in prerequisites.into_iter().chain(owned.iter().copied()) {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game.state.players[0].inventory.clear();
    game
}

fn selection(card: CardId, good: Good, units: u32) -> CardConversionSelection {
    let recipe_index = cards::card(card)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&good))
        .unwrap();
    CardConversionSelection {
        card,
        recipe_index,
        units,
    }
}

fn convert(game: &mut Game, card: CardId, good: Good, units: u32) {
    let selected = selection(card, good, units);
    apply(
        game,
        Command::ConvertCard {
            player: 0,
            card,
            recipe_index: selected.recipe_index,
            units,
        },
    );
    settle(game);
}

fn stored_food(game: &Game, card: CardId) -> u32 {
    game.card_observation(0)
        .animal_states
        .iter()
        .find(|state| state.source.card() == card)
        .and_then(|state| match &state.holding {
            CardAnimalHolding::StoredGoods { goods } => goods.get(&Good::Food).copied(),
            _ => None,
        })
        .unwrap_or(0)
}

fn play_minor(game: &mut Game, command: Command) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(game, |game| game.legal_actions().contains(&command));
    apply(game, command);
    settle(game);
}

#[test]
fn o_animal_interaction_mixed_equipment_keeps_spices_and_mallet_credits_separate() {
    let mut game = fixture(
        &[
            CardId::SchnitzelMallet,
            CardId::Spices,
            CardId::CookingHearth4,
            CardId::MeatSeller,
            CardId::ClayOven,
        ],
        &[],
    );
    game.state.players[0].inventory = goods(&[(Good::Cattle, 3), (Good::Vegetable, 2)]);
    apply(
        &mut game,
        Command::ConvertCardBatch {
            player: 0,
            selections: vec![
                selection(CardId::CookingHearth4, Good::Cattle, 1),
                selection(CardId::MeatSeller, Good::Cattle, 2),
                selection(CardId::CookingHearth4, Good::Vegetable, 2),
            ],
        },
    );
    settle(&mut game);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 21)]));
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        1
    );
    assert_eq!(game.state.lifecycle_trace.iter().filter(|event| {
        event.boundary.is_none()
            && matches!(&event.result,
                Some(LifecycleResult::AbilityConversion { source, input, output, bonus_points: 1, .. })
                if source.card() == CardId::SchnitzelMallet && input.is_empty()
                    && output == &goods(&[(Good::Food, 1)]))
    }).count(), 1);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. })
                if source.card() == CardId::Spices)
            })
            .count(),
        1
    );
}

#[test]
fn o_animal_interaction_nonpan_sheep_food_counts_but_exchange_and_marker_payment_do_not() {
    let mut exchange = fixture(&[CardId::Lederhosen, CardId::SheepFarmer], &[]);
    exchange.state.players[0].inventory = goods(&[(Good::Sheep, 3)]);
    convert(&mut exchange, CardId::SheepFarmer, Good::Sheep, 1);
    assert_eq!(stored_food(&exchange, CardId::Lederhosen), 0);
    assert!(
        !exchange.state.players[0]
            .inventory
            .contains_key(&Good::Food)
    );

    let mut game = fixture(&[CardId::Lederhosen, CardId::Butcher], &[]);
    game.state.players[0].inventory = goods(&[(Good::Sheep, 2)]);
    convert(&mut game, CardId::Butcher, Good::Sheep, 2);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
    assert_eq!(stored_food(&game, CardId::Lederhosen), 2);

    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    let feeding = game.feeding_observation().unwrap();
    assert_eq!(feeding.required, 4);
    assert_eq!(feeding.available_food, 2);
    let before = game.clone();
    assert!(
        game.apply("cannot-feed-markers", Command::Feed { player: 0, food: 4 })
            .is_err()
    );
    assert!(
        game == before,
        "stored markers cannot fund the feeding payment"
    );
    apply(&mut game, Command::Feed { player: 0, food: 2 });
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
    });
    assert_eq!(game.state.players[0].begging, 2);
    assert_eq!(stored_food(&game, CardId::Lederhosen), 2);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
}

#[test]
fn o_animal_interaction_madonna_return_loses_lederhosen_score_and_keeps_earned_mallet_points() {
    let mut game = fixture(
        &[
            CardId::SchnitzelMallet,
            CardId::Lederhosen,
            CardId::CookingHearth4,
        ],
        &[CardId::MadonnaStatue],
    );
    game.state.players[0].inventory = goods(&[(Good::Cattle, 1), (Good::Sheep, 4)]);
    apply(
        &mut game,
        Command::ConvertCardBatch {
            player: 0,
            selections: vec![
                selection(CardId::CookingHearth4, Good::Cattle, 1),
                selection(CardId::CookingHearth4, Good::Sheep, 4),
            ],
        },
    );
    settle(&mut game);
    assert_eq!(stored_food(&game, CardId::Lederhosen), 4);
    assert_eq!(game.calculate_outcome().scores[0].cards, 5);
    let food_before = game.state.players[0].inventory[&Good::Food];
    play_minor(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::MadonnaStatue,
            cost: CostChoice::ReturnImprovements {
                cards: vec![CardId::SchnitzelMallet, CardId::Lederhosen],
            },
        },
    );
    for card in [CardId::SchnitzelMallet, CardId::Lederhosen] {
        assert!(game.state.card_table.activation(card).is_none());
    }
    assert_eq!(stored_food(&game, CardId::Lederhosen), 0);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food_before);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        1
    );
    assert_eq!(game.calculate_outcome().scores[0].cards, 4);
}

#[test]
fn o_animal_interaction_family_threshold_excludes_guests_and_resident_but_includes_newborn() {
    let mut game = fixture(&[CardId::Lederhosen, CardId::Butcher], &[CardId::ReedHut]);
    game.state.players[0].inventory = goods(&[(Good::Sheep, 4), (Good::Wood, 1), (Good::Reed, 4)]);
    convert(&mut game, CardId::Butcher, Good::Sheep, 4);
    assert_eq!(game.calculate_outcome().scores[0].cards, 3);
    play_minor(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::ReedHut,
            cost: CostChoice::Resources,
        },
    );
    assert!(game.state.players[0].reed_hut_resident.is_some());
    assert_eq!(game.calculate_outcome().scores[0].cards, 4);
    game.state.round = 14;
    game.state.current_player = Some(0);
    game.state.players[0].guest_workers.push(GuestWorker {
        use_decision: worker_availability::GuestUseDecision::Accepted,
        round: 14,
        space: None,
        timing: worker_availability::GuestPlacementTiming::Ordinary,
    });
    assert_eq!(game.calculate_outcome().scores[0].cards, 4);
    set_current_round_space_for_test(&mut game, "family_growth_without_room");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "family_growth_without_room".into(),
        },
    );
    let grow = Command::ChooseFamilyGrowthDestination {
        player: 0,
        destination: FamilyGrowthDestination::Supply,
    };
    until(&mut game, |game| game.legal_actions().contains(&grow));
    apply(&mut game, grow);
    settle(&mut game);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert_eq!(stored_food(&game, CardId::Lederhosen), 4);
    assert_eq!(game.calculate_outcome().scores[0].cards, 3);
}
