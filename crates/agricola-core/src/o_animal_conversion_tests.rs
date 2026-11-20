use super::*;
use crate::card_animals::CardAnimalHolding;
use crate::rule_actions::TimingContext;

fn id(raw: u32) -> CardId {
    CardId::try_from(raw).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("o-animal-{}", game.ledger.len()), command)
        .unwrap();
}
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if ready(game) {
            return;
        }
        apply(game, game.recommend().expect("short boundary continues"));
    }
    panic!("short animal boundary was not reached");
}
fn fixture(cards: &[CardId]) -> Game {
    let mut game = Game::new(9137, 0).unwrap();
    game.state.card_table = CardTable::new([
        [
            vec![CardId::Carpenter, CardId::Patron, CardId::MasterBaker],
            cards
                .iter()
                .copied()
                .filter(|c| cards::metadata(*c).kind != cards::CardKind::MajorImprovement)
                .collect(),
        ]
        .concat(),
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 20), (Good::Stone, 1), (Good::Clay, 2)]);
    for card in [CardId::Carpenter, CardId::Patron, CardId::MasterBaker]
        .into_iter()
        .chain(cards.iter().copied())
    {
        let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                fee,
                game.state.round,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game
}

#[test]
fn o_animal_mallet_and_lederhosen_printed_cost_and_prerequisites() {
    for (raw, occupations, cost) in [
        (105018, 2, goods(&[(Good::Stone, 1)])),
        (105023, 3, Inventory::new()),
    ] {
        let definition = cards::card(id(raw)).expect("Ö minor is executable");
        assert_eq!(definition.kind, cards::CardKind::MinorImprovement);
        assert_eq!(definition.cost, cards::CardCost::Resources { goods: cost });
        assert_eq!(
            definition.prerequisite,
            cards::Prerequisite::Occupations {
                minimum: occupations
            }
        );
        assert_eq!(definition.printed_points, 0);
    }
}

#[test]
fn o_animal_mallet_rewards_only_actual_pan_cattle_in_mixed_batch() {
    let mallet = id(105018);
    let mut game = fixture(&[mallet]);
    let operation = game.operation("goods-convert", None).unwrap();
    let contribution = |card, good, count, output| ConversionContribution {
        source: crate::mooch::ConversionSource::Owned {
            source: crate::occupation_sources::RuleSource::Physical {
                source: crate::occupation_sources::PhysicalRuleSource {
                    card,
                    owner: 0,
                    activation_event_id: 1,
                },
            },
        },
        deferred_output: Inventory::new(),
        card,
        recipe_index: 0,
        opportunity_id: None,
        units: count,
        input: goods(&[(good, count)]),
        output: goods(&[(Good::Food, output)]),
        bonus_points: 0,
    };
    let event = LifecycleEvent {
        action_cause: None,
        operation,
        boundary: Some(Boundary::After),
        round: 1,
        actor: Some(0),
        subject: None,
        result: Some(LifecycleResult::CardConversionBatch {
            input: goods(&[(Good::Cattle, 5), (Good::Sheep, 2)]),
            output: goods(&[(Good::Food, 27)]),
            contributions: vec![
                contribution(CardId::CookingHearth4, Good::Cattle, 2, 8),
                contribution(CardId::Barbecue, Good::Cattle, 3, 15),
                contribution(CardId::Fireplace2, Good::Sheep, 2, 4),
            ],
            transfer_target: GoodsSource::GeneralStock,
        }),
    };
    game.enter_timing(TimingContext::from_lifecycle(&event).unwrap())
        .unwrap();
    until(&mut game, |g| {
        g.state.lifecycle.is_empty() && g.state.timing_frames.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 22);
    assert_eq!(
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        2
    );
    assert_eq!(game.state.lifecycle_trace.iter().filter(|e| e.boundary.is_none() && matches!(&e.result, Some(LifecycleResult::AbilityConversion { source, bonus_points: 2, input, output, .. }) if source.card() == mallet && input.is_empty() && output == &goods(&[(Good::Food, 2)]))).count(), 1);
}

#[test]
fn o_animal_lederhosen_stores_supply_food_without_personal_payment_or_claim() {
    let leder = id(105023);
    let mut game = fixture(&[leder]);
    game.state.players[0].inventory.clear();
    let event = LifecycleEvent {
        action_cause: None,
        operation: game.operation("goods-convert", None).unwrap(),
        boundary: Some(Boundary::After),
        round: 1,
        actor: Some(0),
        subject: None,
        result: Some(LifecycleResult::CardConversion {
            source: crate::mooch::ConversionSource::Owned {
                source: crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::Fireplace2,
                        owner: 0,
                        activation_event_id: 1,
                    },
                },
            },
            deferred_output: Inventory::new(),
            bonus_points: 0,
            source_card: CardId::Fireplace2,
            recipe_index: 0,
            opportunity_id: None,
            input: goods(&[(Good::Sheep, 4), (Good::Boar, 3)]),
            output: goods(&[(Good::Food, 14)]),
            transfer_target: GoodsSource::GeneralStock,
        }),
    };
    game.enter_timing(TimingContext::from_lifecycle(&event).unwrap())
        .unwrap();
    until(&mut game, |g| {
        g.state.lifecycle.is_empty() && g.state.timing_frames.is_empty()
    });
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(
        game.state.card_animal_states[0].holding,
        CardAnimalHolding::StoredGoods {
            goods: goods(&[(Good::Food, 4)])
        }
    );
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .all(|e| e.operation.target != "goods-pay" && e.operation.target != "goods-receive")
    );
    let before = game.calculate_outcome().scores[0].cards;
    assert_eq!(before, 3);
    game.state.players[0].workers.push(None);
    assert_eq!(game.calculate_outcome().scores[0].cards, 2);
    game.state.players[0].workers.extend([None, None]);
    assert_eq!(game.calculate_outcome().scores[0].cards, 0);
}

#[test]
fn o_animal_lederhosen_actual_conversion_can_share_pelts_without_taking_food() {
    let leder = id(105023);
    let mut game = fixture(&[leder, CardId::Pelts, CardId::Fireplace2]);
    game.state.players[0].inventory = goods(&[(Good::Sheep, 2)]);
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|r| r.input_per_unit.contains_key(&Good::Sheep))
        .unwrap();
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index,
            units: 2,
        },
    );
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Pelts))
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::Pelts)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::StoreConversionGoods { amount: 2 },
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty() && g.state.timing_frames.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(
        game.state
            .card_animal_states
            .iter()
            .find(|s| s.source.card() == leder)
            .unwrap()
            .holding,
        CardAnimalHolding::StoredGoods {
            goods: goods(&[(Good::Food, 2)])
        }
    );
    assert_eq!(
        game.state
            .card_animal_states
            .iter()
            .find(|s| s.source.card() == CardId::Pelts)
            .unwrap()
            .holding,
        CardAnimalHolding::StoredGoods {
            goods: goods(&[(Good::Food, 2)])
        }
    );
}

#[test]
fn o_animal_normal_e_o_hand_lederhosen_save_retry_undo_public_record() {
    let leder = id(105023);
    let decks = vec![cards::Deck::E, cards::Deck::O];
    let seed = (0..300)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&leder)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    for _ in 0..1000 {
        if game
            .legal_actions()
            .iter()
            .any(|c| matches!(c, Command::ChooseCard { card, .. } if *card == leder))
        {
            break;
        }
        let commands = game.legal_actions();
        let occupations = game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .iter()
            .filter(|&&c| cards::metadata(c).kind == cards::CardKind::Occupation)
            .count();
        let command = if game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            commands.iter().find(|c| matches!(c, Command::Place { player: 0, space, .. } if space == if occupations < 3 { "occupation" } else { "starting_player" })).or_else(|| commands.iter().find(|c| matches!(c, Command::Place { player: 0, space, .. } if space == "day_laborer"))).cloned()
        } else if game.state.pending.as_ref().is_some_and(|p| p.player == 0) && occupations < 3 {
            commands.iter().find(|c| matches!(c, Command::ChooseCard { card, .. } if cards::metadata(*card).kind == cards::CardKind::Occupation)).cloned()
        } else {
            None
        };
        let command = command
            .or_else(|| game.recommend())
            .expect("short real hand continues");
        apply(&mut game, command);
    }
    assert!(game.state.round <= 4);
    let before = game.undo.as_ref().unwrap().clone();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::ChooseCard {
        player: 0,
        card: leder,
        cost: cards::CostChoice::Resources,
    };
    let transition = game.apply("o-leder-normal", command.clone()).unwrap();
    assert_eq!(
        game.apply("o-leder-normal", command.clone()).unwrap(),
        transition
    );
    assert_eq!(
        restored.apply("o-leder-normal", command).unwrap(),
        transition
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game == restored, "restored animal conversion differs");
    game.validate().unwrap();
    assert!(game.state.card_table.owned(0).unwrap().contains(&leder));
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "animal conversion public replay differs"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before.state,
        "Undo did not restore animal conversion state"
    );
}
