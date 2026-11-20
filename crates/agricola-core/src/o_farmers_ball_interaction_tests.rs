use super::*;
use crate::card_animals::CardAnimalHolding;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("ball-interaction-{}", game.ledger.len()),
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
    if let Some(housing) = game.housing_observation() {
        return Command::ChooseHousing {
            player: housing.player,
            plan: housing.recommended,
        };
    }
    game.recommend().unwrap_or(Command::Advance)
}

fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..500 {
        if ready(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!("Farmers Ball interaction did not reach its boundary");
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn fixture(owner: usize, owned: &[Vec<CardId>; PLAYER_COUNT], hand: &[CardId]) -> Game {
    let mut game = Game::new(105_015, owner).unwrap();
    let prerequisites = [CardId::Woodcutter, CardId::WellBuilder, CardId::ClayMixer];
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        owned[player]
            .iter()
            .copied()
            .chain(
                (player == owner)
                    .then_some(prerequisites)
                    .into_iter()
                    .flatten(),
            )
            .chain((player == owner).then_some(CardId::FarmersBall))
            .chain(
                (player == owner)
                    .then_some(hand)
                    .into_iter()
                    .flatten()
                    .copied(),
            )
            .filter(|&card| cards::metadata(card).kind != cards::CardKind::MajorImprovement)
            .collect()
    }))
    .unwrap();
    for (player, cards) in owned.iter().enumerate() {
        game.state.players[player].inventory = goods(&[
            (Good::Food, 30),
            (Good::Wood, 30),
            (Good::Clay, 30),
            (Good::Reed, 30),
            (Good::Stone, 30),
        ]);
        for card in cards.iter().copied().chain(
            (player == owner)
                .then_some(prerequisites)
                .into_iter()
                .flatten(),
        ) {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    player,
                    card,
                    &game.state.players[player].inventory,
                    CostChoice::Resources,
                    (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                    1,
                )
                .unwrap();
            farm_actions::pay_inventory(
                &mut game.state.players[player].inventory,
                &prepared.quote().pay,
            )
            .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
        game.state.players[player].inventory.clear();
    }
    game
}

fn play_ball(game: &mut Game, owner: usize) {
    apply(
        game,
        Command::Place {
            player: owner,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let command = Command::ChooseCard {
        player: owner,
        card: CardId::FarmersBall,
        cost: CostChoice::Resources,
    };
    until(game, |game| game.legal_actions().contains(&command));
    apply(game, command);
    until(game, |game| game.table_conversion_observation().is_some());
}

fn choose(game: &mut Game, accept: bool) {
    let offer = game.table_conversion_observation().unwrap();
    apply(
        game,
        Command::ChooseTableConversion {
            player: offer.player,
            offer: offer.offer,
            accept,
        },
    );
}

fn offer_for(game: &mut Game, player: usize) {
    until(game, |game| {
        game.table_conversion_observation()
            .is_some_and(|offer| offer.player == player)
    });
}

fn selection(card: CardId, good: Good) -> CardConversionSelection {
    CardConversionSelection {
        card,
        recipe_index: cards::card(card)
            .unwrap()
            .conversions
            .iter()
            .position(|recipe| recipe.input_per_unit.contains_key(&good))
            .unwrap(),
        units: 1,
    }
}

fn points(game: &Game, player: usize) -> i64 {
    earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, player)
}

fn stored_food(game: &Game, player: usize) -> u32 {
    if !game
        .state
        .card_table
        .owned(player)
        .unwrap()
        .contains(&CardId::Lederhosen)
    {
        return 0;
    }
    game.card_observation(player)
        .animal_states
        .iter()
        .find(|state| state.source.card() == CardId::Lederhosen)
        .and_then(|state| match &state.holding {
            CardAnimalHolding::StoredGoods { goods } => goods.get(&Good::Food).copied(),
            _ => None,
        })
        .unwrap_or(0)
}

#[test]
fn o_ball_interaction_foreign_cooking_resolves_mallet_and_spices_before_payment() {
    let mut owned = std::array::from_fn(|_| vec![]);
    owned[1] = vec![
        CardId::Baker,
        CardId::Cook,
        CardId::WoodCarver,
        CardId::CookingHearth4,
        CardId::SchnitzelMallet,
        CardId::Spices,
    ];
    let mut game = fixture(0, &owned, &[]);
    game.state.players[1].inventory = goods(&[(Good::Cattle, 1), (Good::Vegetable, 1)]);
    play_ball(&mut game, 0);
    choose(&mut game, false);
    offer_for(&mut game, 1);
    let reference = game.table_conversion_observation().unwrap().offer;
    let conversion = Command::ConvertCardBatch {
        player: 1,
        selections: vec![
            selection(CardId::CookingHearth4, Good::Cattle),
            selection(CardId::CookingHearth4, Good::Vegetable),
        ],
    };
    for good in [Good::Cattle, Good::Vegetable] {
        let selected = selection(CardId::CookingHearth4, good);
        assert!(game.legal_actions().contains(&Command::ConvertCard {
            player: 1,
            card: selected.card,
            recipe_index: selected.recipe_index,
            units: 1,
        }));
    }
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let result = game
        .apply("foreign-ball-cooking", conversion.clone())
        .unwrap();
    assert_eq!(
        game.apply("foreign-ball-cooking", conversion.clone())
            .unwrap(),
        result
    );
    restored.apply("foreign-ball-cooking", conversion).unwrap();
    for candidate in [&mut game, &mut restored] {
        offer_for(candidate, 1);
        assert_eq!(
            candidate.table_conversion_observation().unwrap().offer,
            reference
        );
        assert_eq!(
            candidate.state.players[1].inventory,
            goods(&[(Good::Food, 9)])
        );
        assert_eq!(points(candidate, 1), 1);
        assert_eq!(points(candidate, 0), 0);
        choose(candidate, true);
        offer_for(candidate, 2);
        assert_eq!(
            candidate.state.players[1].inventory,
            goods(&[(Good::Food, 4)])
        );
        assert_eq!(points(candidate, 1), 4);
        assert!(candidate.state.players[0].inventory.is_empty());
        assert!(candidate.state.lifecycle_trace.iter().any(|event| {
            event.actor == Some(1)
                && event.boundary.is_none()
                && matches!(&event.result,
                    Some(LifecycleResult::TableConversion { source, input, bonus_points: 3, .. })
                    if source.card == CardId::FarmersBall && source.owner == 0
                        && input == &goods(&[(Good::Food, 5)]))
        }));
    }
    assert!(
        game == restored,
        "foreign cooking and payment resume identically"
    );
}

#[test]
fn o_ball_interaction_lederhosen_markers_do_not_fund_a_foreign_offer() {
    let mut owned = std::array::from_fn(|_| vec![]);
    owned[1] = vec![
        CardId::Baker,
        CardId::Cook,
        CardId::WoodCarver,
        CardId::CookingHearth4,
        CardId::Lederhosen,
    ];
    let mut game = fixture(0, &owned, &[]);
    game.state.players[1].inventory = goods(&[(Good::Food, 2), (Good::Sheep, 1), (Good::Grain, 1)]);
    play_ball(&mut game, 0);
    choose(&mut game, false);
    offer_for(&mut game, 1);
    let selected = selection(CardId::CookingHearth4, Good::Sheep);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 1,
            card: selected.card,
            recipe_index: selected.recipe_index,
            units: 1,
        },
    );
    offer_for(&mut game, 1);
    assert_eq!(stored_food(&game, 1), 1);
    assert_eq!(stored_food(&game, 0), 0);
    assert_eq!(game.state.players[1].inventory[&Good::Food], 4);
    let reference = game.table_conversion_observation().unwrap().offer;
    let before = game.clone();
    assert!(
        game.apply(
            "card-marker-is-not-stock",
            Command::ChooseTableConversion {
                player: 1,
                offer: reference,
                accept: true,
            }
        )
        .is_err()
    );
    assert!(game == before, "an unfunded offer changes no state");
    apply(
        &mut game,
        Command::ConvertRaw {
            player: 1,
            good: Good::Grain,
            amount: 1,
        },
    );
    offer_for(&mut game, 1);
    choose(&mut game, true);
    offer_for(&mut game, 2);
    assert!(game.state.players[1].inventory.is_empty());
    assert_eq!(stored_food(&game, 1), 1);
    assert_eq!(points(&game, 1), 3);
}

#[test]
fn o_ball_interaction_clockwise_foreign_resource_conversion_rejects_stale_actor_and_source() {
    let mut owned = std::array::from_fn(|_| vec![]);
    owned[4] = vec![CardId::Tinsmith, CardId::Potter];
    let mut game = fixture(3, &owned, &[]);
    game.state.players[4].inventory = goods(&[(Good::Food, 2), (Good::Clay, 3)]);
    play_ball(&mut game, 3);
    assert_eq!(game.table_conversion_observation().unwrap().player, 3);
    let old = game.table_conversion_observation().unwrap().offer;
    choose(&mut game, false);
    offer_for(&mut game, 4);
    let current = game.table_conversion_observation().unwrap().offer;
    let mut altered = current;
    altered.source.owner = 4;
    for command in [
        Command::ChooseTableConversion {
            player: 4,
            offer: old,
            accept: false,
        },
        Command::ChooseTableConversion {
            player: 3,
            offer: current,
            accept: false,
        },
        Command::ChooseTableConversion {
            player: 4,
            offer: altered,
            accept: false,
        },
    ] {
        let before = game.clone();
        assert!(game.apply("invalid-ball-reference", command).is_err());
        assert!(
            game == before,
            "invalid source, actor, or opportunity is atomic"
        );
    }
    assert!(!game.legal_actions().iter().any(|command| matches!(
        command,
        Command::ConvertCard {
            card: CardId::Potter,
            ..
        }
    )));
    let selected = selection(CardId::Tinsmith, Good::Clay);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 4,
            card: selected.card,
            recipe_index: selected.recipe_index,
            units: 3,
        },
    );
    offer_for(&mut game, 4);
    assert_eq!(game.state.players[4].inventory, goods(&[(Good::Food, 5)]));
    choose(&mut game, true);
    offer_for(&mut game, 0);
    assert_eq!(points(&game, 4), 3);
    for player in [0, 1, 2] {
        assert_eq!(game.table_conversion_observation().unwrap().player, player);
        choose(&mut game, false);
        if player != 2 {
            offer_for(&mut game, player + 1);
        }
    }
    until(&mut game, settled);
    assert_eq!(
        game.state
            .card_table
            .owned(3)
            .unwrap()
            .iter()
            .filter(|&&card| card == CardId::FarmersBall)
            .count(),
        1
    );
}

#[test]
fn o_ball_interaction_madonna_return_keeps_completed_points_and_does_not_repeat_the_table_offer() {
    let mut owned = std::array::from_fn(|_| vec![]);
    owned[0] = vec![CardId::Spices];
    let mut game = fixture(0, &owned, &[CardId::MadonnaStatue]);
    game.state.players[0].inventory = goods(&[(Good::Food, 5)]);
    set_current_round_space_for_test(&mut game, "major_or_minor");
    play_ball(&mut game, 0);
    choose(&mut game, true);
    for player in 1..PLAYER_COUNT {
        offer_for(&mut game, player);
        choose(&mut game, false);
    }
    until(&mut game, |game| {
        settled(game) && game.state.current_player == Some(0)
    });
    assert_eq!(points(&game, 0), 3);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "major_or_minor".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::MadonnaStatue,
                    ..
                }
            )
        })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseCard {
                card: CardId::MadonnaStatue,
                cost: CostChoice::ReturnImprovements { cards }, ..
            } if cards.len() == 2 && cards.contains(&CardId::FarmersBall)
                && cards.contains(&CardId::Spices))
        })
        .unwrap();
    apply(&mut game, command);
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .activation(CardId::FarmersBall)
            .is_none()
    );
    assert_eq!(points(&game, 0), 3);
    assert_eq!(game.calculate_outcome().scores[0].cards, 5);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && matches!(&event.result,
            Some(LifecycleResult::TableConversion { source, bonus_points: 3, .. })
            if source.card == CardId::FarmersBall)
            })
            .count(),
        1
    );
    assert!(game.table_conversion_observation().is_none());
}
