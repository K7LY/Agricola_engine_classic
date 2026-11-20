use super::*;
use cards::{CardError, FarmFacts, PlayPlanContext};

fn golden() -> CardId {
    CardId::try_from(107013).unwrap()
}
fn substitute(source: CardId, from: Good, to: Good, base: CostChoice) -> CostChoice {
    serde_json::from_value(serde_json::json!({"kind":"resource_substitution","source":source,"from":from,"to":to,"base":base})).unwrap()
}
fn quote(id: CardId, owned: &[CardId], choice: CostChoice) -> Result<cards::PlayQuote, CardError> {
    cards::plan_play(
        id,
        &PlayPlanContext {
            owned_cards: owned,
            occupations: 0,
            other_player_occupations: &[],
            farm: FarmFacts {
                house_material: farm::HouseMaterial::Clay,
                ..FarmFacts::default()
            },
            occupation_food_cost: Some(1),
            round: 1,
        },
        choice,
    )
}

#[test]
fn cz_golden_hands_replaces_one_resource_with_each_other_building_resource() {
    let owned = [golden()];
    for (card, from) in [
        (CardId::Fireplace2, Good::Clay),
        (CardId::Joinery, Good::Wood),
        (CardId::BasketmakersWorkshop, Good::Reed),
        (CardId::Joinery, Good::Stone),
    ] {
        let choices = cards::play_cost_choices(card, &owned, FarmFacts::default()).unwrap();
        assert!(choices.contains(&CostChoice::Resources));
        let ordinary = quote(card, &owned, CostChoice::Resources).unwrap().pay;
        for to in [Good::Wood, Good::Clay, Good::Reed, Good::Stone] {
            if from == to {
                continue;
            }
            let choice = substitute(golden(), from, to, CostChoice::Resources);
            assert!(choices.contains(&choice), "{card:?}: {from:?} to {to:?}");
            let mut expected = ordinary.clone();
            *expected.get_mut(&from).unwrap() -= 1;
            expected.retain(|_, amount| *amount > 0);
            *expected.entry(to).or_default() += 1;
            assert_eq!(quote(card, &owned, choice).unwrap().pay, expected);
        }
    }
}

#[test]
fn cz_golden_hands_rejects_non_resources_identity_duplicate_and_lost_source() {
    let owned = [golden()];
    for non_resource in [
        Good::Food,
        Good::Grain,
        Good::Vegetable,
        Good::Sheep,
        Good::Boar,
        Good::Cattle,
    ] {
        for (from, to) in [(Good::Clay, non_resource), (non_resource, Good::Wood)] {
            assert_eq!(
                quote(
                    CardId::Fireplace2,
                    &owned,
                    substitute(golden(), from, to, CostChoice::Resources)
                ),
                Err(CardError::InvalidCostChoice)
            );
        }
    }
    for (from, to) in [(Good::Clay, Good::Clay), (Good::Reed, Good::Wood)] {
        assert_eq!(
            quote(
                CardId::Fireplace2,
                &owned,
                substitute(golden(), from, to, CostChoice::Resources)
            ),
            Err(CardError::InvalidCostChoice)
        );
    }
    let one = substitute(golden(), Good::Clay, Good::Stone, CostChoice::Resources);
    assert_eq!(
        quote(CardId::Fireplace2, &[], one.clone()),
        Err(CardError::InvalidCostChoice)
    );
    assert_eq!(
        quote(
            CardId::Fireplace2,
            &[golden(), CardId::Woodcutter],
            substitute(
                CardId::Woodcutter,
                Good::Clay,
                Good::Wood,
                CostChoice::Resources
            )
        ),
        Err(CardError::InvalidCostChoice)
    );
    assert_eq!(
        quote(
            CardId::Fireplace2,
            &owned,
            substitute(golden(), Good::Clay, Good::Wood, one)
        ),
        Err(CardError::InvalidCostChoice)
    );
    assert_eq!(
        quote(
            CardId::Woodcutter,
            &owned,
            substitute(golden(), Good::Food, Good::Wood, CostChoice::Resources)
        ),
        Err(CardError::InvalidCostChoice)
    );
}

#[test]
fn cz_golden_hands_combines_two_distinct_substitution_sources() {
    for owned in [
        [golden(), CardId::Environmentalist],
        [CardId::Environmentalist, golden()],
    ] {
        for (first, first_to, second, second_to) in [
            (golden(), Good::Stone, CardId::Environmentalist, Good::Wood),
            (CardId::Environmentalist, Good::Wood, golden(), Good::Stone),
        ] {
            let choice = substitute(
                first,
                Good::Clay,
                first_to,
                substitute(second, Good::Clay, second_to, CostChoice::Resources),
            );
            assert_eq!(
                quote(CardId::Fireplace2, &owned, choice.clone())
                    .unwrap()
                    .pay,
                goods(&[(Good::Wood, 1), (Good::Stone, 1)])
            );
            assert!(
                cards::play_cost_choices(CardId::Fireplace2, &owned, FarmFacts::default())
                    .unwrap()
                    .contains(&choice)
            );
        }
        for duplicate in owned {
            let other = if duplicate == golden() {
                CardId::Environmentalist
            } else {
                golden()
            };
            let choice = substitute(
                duplicate,
                Good::Clay,
                Good::Wood,
                substitute(
                    other,
                    Good::Clay,
                    Good::Wood,
                    substitute(duplicate, Good::Clay, Good::Wood, CostChoice::Resources),
                ),
            );
            assert_eq!(
                quote(CardId::Fireplace3, &owned, choice),
                Err(CardError::InvalidCostChoice)
            );
        }
    }
    let reed = substitute(
        CardId::Environmentalist,
        Good::Reed,
        Good::Wood,
        substitute(golden(), Good::Stone, Good::Clay, CostChoice::Resources),
    );
    let owned = [golden(), CardId::Environmentalist];
    assert_eq!(
        quote(CardId::BasketmakersWorkshop, &owned, reed.clone())
            .unwrap()
            .pay,
        goods(&[
            (Good::Wood, 1),
            (Good::Clay, 1),
            (Good::Reed, 1),
            (Good::Stone, 1)
        ])
    );
    assert!(
        cards::play_cost_choices(CardId::BasketmakersWorkshop, &owned, FarmFacts::default())
            .unwrap()
            .contains(&reed)
    );
    assert_eq!(
        quote(
            CardId::Fireplace2,
            &[golden(), CardId::Environmentalist],
            substitute(
                CardId::Environmentalist,
                Good::Clay,
                Good::Stone,
                CostChoice::Resources
            )
        ),
        Err(CardError::InvalidCostChoice)
    );
}

#[test]
fn cz_golden_hands_combines_substitution_and_single_discount_budgets() {
    let owned = [golden(), CardId::Manufacturer, CardId::WoodCarver];
    let choice = CostChoice::WoodCarver {
        base: Box::new(substitute(
            golden(),
            Good::Stone,
            Good::Wood,
            CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: goods(&[(Good::Wood, 2)]),
            },
        )),
    };
    assert_eq!(
        quote(CardId::Joinery, &owned, choice.clone()).unwrap().pay,
        goods(&[(Good::Stone, 1)])
    );

    let owned = [
        golden(),
        CardId::Environmentalist,
        CardId::Manufacturer,
        CardId::WoodCarver,
    ];
    let choice = CostChoice::WoodCarver {
        base: Box::new(substitute(
            golden(),
            Good::Stone,
            Good::Reed,
            substitute(
                CardId::Environmentalist,
                Good::Stone,
                Good::Wood,
                CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: goods(&[(Good::Wood, 2)]),
                },
            ),
        )),
    };
    assert_eq!(
        quote(CardId::Joinery, &owned, choice.clone()).unwrap().pay,
        goods(&[(Good::Reed, 1)])
    );
    let mut game = Game::new(107_013, 0).unwrap();
    game.state.card_table =
        CardTable::new([owned.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
    for id in owned {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                id,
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
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Reed, 1)]);
    assert!(
        game.card_cost_choices(0, CardId::Joinery, &owned)
            .contains(&choice)
    );
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::Joinery)
            .contains(&Command::ChooseCard {
                player: 0,
                card: CardId::Joinery,
                cost: choice
            })
    );
}

#[test]
fn cz_golden_hands_destination_is_required_and_whole_return_is_not_substituted() {
    let missing = serde_json::json!({"kind":"resource_substitution","source":golden(),"from":"clay","base":{"kind":"resources"}});
    assert!(serde_json::from_value::<CostChoice>(missing).is_err());
    let owned = [golden(), CardId::Fireplace2];
    let returned = CostChoice::ReturnImprovement {
        card: CardId::Fireplace2,
    };
    let ordinary = quote(CardId::CookingHearth4, &owned, returned.clone()).unwrap();
    assert!(ordinary.pay.is_empty());
    assert_eq!(ordinary.return_cards, vec![CardId::Fireplace2]);
    let choice = substitute(golden(), Good::Clay, Good::Wood, returned.clone());
    let choices =
        cards::play_cost_choices(CardId::CookingHearth4, &owned, FarmFacts::default()).unwrap();
    assert!(choices.contains(&returned));
    assert!(!choices.contains(&choice));
    assert_eq!(
        quote(CardId::CookingHearth4, &owned, choice),
        Err(CardError::InvalidCostChoice)
    );
}

#[test]
fn cz_golden_hands_free_improvement_has_no_resource_to_substitute() {
    let owned = [golden(), CardId::Ceramics];
    assert!(
        quote(CardId::Pottery, &owned, CostChoice::Resources)
            .unwrap()
            .pay
            .is_empty()
    );
    assert!(
        cards::play_cost_choices(CardId::Pottery, &owned, FarmFacts::default())
            .unwrap()
            .iter()
            .all(|choice| !matches!(choice, CostChoice::ResourceSubstitution { .. }))
    );
    assert_eq!(
        quote(
            CardId::Pottery,
            &owned,
            substitute(golden(), Good::Clay, Good::Wood, CostChoice::Resources)
        ),
        Err(CardError::InvalidCostChoice)
    );
}

#[test]
fn cz_golden_hands_wire_rejects_resource_dictionaries_and_extra_fields() {
    let choice = substitute(golden(), Good::Clay, Good::Wood, CostChoice::Resources);
    let wire = serde_json::to_value(&choice).unwrap();
    assert_eq!(
        serde_json::from_value::<CostChoice>(wire.clone()).unwrap(),
        choice
    );
    for (field, value) in [
        ("source", serde_json::json!({"id":107013})),
        ("from", serde_json::json!({"clay":1})),
        ("to", serde_json::json!({"wood":1})),
        ("base", serde_json::json!({"kind":"resources","goods":{}})),
    ] {
        let mut malformed = wire.clone();
        malformed[field] = value;
        assert!(
            serde_json::from_value::<CostChoice>(malformed).is_err(),
            "{field}"
        );
    }
    let mut extra = wire;
    extra["amount"] = 1.into();
    assert!(serde_json::from_value::<CostChoice>(extra).is_err());
    assert!(serde_json::from_str::<CostChoice>(
        r#"{"kind":"resource_substitution","source":107013,"from":"clay","to":"wood","to":"stone","base":{"kind":"resources"}}"#
    ).is_err());
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("golden-{}", game.ledger.len()), command)
        .unwrap();
}
fn progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |c| Command::ChooseEffect {
                    player: timing.player,
                    key: c.key,
                },
            )
    } else {
        game.legal_actions().into_iter().find(|c|matches!(c,Command::Place{space,..} if !["starting_player","major_or_minor","occupation","p5_occupation_or_family_growth"].contains(&space.as_str())))
            .unwrap_or_else(||game.recommend().expect("two-round setup has a continuation"))
    };
    apply(game, command);
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..900 {
        if condition(game) {
            return;
        }
        progress(game);
    }
    panic!("two-round card setup did not reach its boundary");
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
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

#[test]
fn cz_golden_hands_normal_deal_actual_payment_save_retry_undo_and_record() {
    let seed = (0..500)
        .find(|&seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
            game.round_order[0] == "major_or_minor"
                && game.state.card_table.hand(0).unwrap().contains(&golden())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
    place(&mut game, 0, "p5_wood_4");
    until(&mut game, |g| {
        settled(g) && g.state.current_player == Some(0)
    });
    place(&mut game, 1, "starting_player");
    until(&mut game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ChooseCard{card,..} if *card==golden()))
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: golden(),
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.round == 2 && settled(g) && g.state.current_player == Some(0)
    });
    assert!(game.state.card_table.owned(0).unwrap().contains(&golden()));
    let golden_paid = game
        .state
        .trace
        .iter()
        .find_map(|event| {
            event
                .card
                .as_ref()
                .filter(|fact| fact.card == golden() && fact.result.is_some())
        })
        .unwrap();
    assert_eq!(golden_paid.payment, goods(&[(Good::Food, 1)]));
    place(&mut game, 0, "p5_clay_3");
    until(&mut game, |g| {
        settled(g) && g.state.current_player == Some(0)
    });
    let before = game.clone();
    let stock = game.state.players[0].inventory.clone();
    let cost = substitute(golden(), Good::Clay, Good::Wood, CostChoice::Resources);
    place(&mut game, 1, "major_or_minor");
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c|matches!(c,Command::ChooseCard{card:CardId::Fireplace2,cost:selected,..} if selected==&cost))
    });
    let awaiting_payment = game.clone();
    assert!(
        game.apply(
            "golden-invalid-duplicate",
            Command::ChooseCard {
                player: 0,
                card: CardId::Fireplace2,
                cost: substitute(
                    golden(),
                    Good::Clay,
                    Good::Wood,
                    substitute(golden(), Good::Clay, Good::Wood, CostChoice::Resources)
                ),
            }
        )
        .is_err()
    );
    assert!(
        game == awaiting_payment,
        "rejected payment leaves the pending purchase unchanged"
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Fireplace2,
        cost,
    };
    let transition = game.apply("golden-payment", command.clone()).unwrap();
    assert_eq!(
        game.apply("golden-payment", command.clone()).unwrap(),
        transition
    );
    assert_eq!(saved.apply("golden-payment", command).unwrap(), transition);
    until(&mut game, settled);
    until(&mut saved, settled);
    assert!(game == saved, "restored purchase reaches the same game");
    let mut expected = stock;
    for good in [Good::Clay, Good::Wood] {
        *expected.get_mut(&good).unwrap() -= 1;
    }
    expected.retain(|_, amount| *amount > 0);
    assert_eq!(game.state.players[0].inventory, expected);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    let fireplace_paid = game
        .state
        .trace
        .iter()
        .find_map(|event| {
            event
                .card
                .as_ref()
                .filter(|fact| fact.card == CardId::Fireplace2 && fact.result.is_some())
        })
        .unwrap();
    assert_eq!(
        fireplace_paid.payment,
        goods(&[(Good::Clay, 1), (Good::Wood, 1)])
    );
    game.validate().unwrap();
    let replay = game.record().replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "public record reproduces the settled purchase"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before.state,
        "undo restores the previous worker turn"
    );
    assert!(
        game.record() == before.record(),
        "undo removes the purchase from the public record"
    );
}
