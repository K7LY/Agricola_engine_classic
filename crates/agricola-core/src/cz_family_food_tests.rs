use super::*;
use crate::worker_availability::GuestPlacementTiming;

fn only_child() -> CardId {
    CardId::try_from(107009).unwrap()
}
fn beer_festival() -> CardId {
    CardId::try_from(107015).unwrap()
}

#[test]
fn cz_only_child_wood_follows_remaining_rounds() {
    let source = only_child();
    for (round, amount) in [(1, 3), (5, 3), (6, 2), (8, 2), (9, 1), (11, 1)] {
        assert_eq!(
            cards::on_play(source, round).unwrap(),
            vec![cards::Effect::Receive {
                source,
                goods: goods(&[(Good::Wood, amount)]),
            }]
        );
    }
    for round in 12..=14 {
        assert!(cards::on_play(source, round).unwrap().is_empty());
    }
}

#[test]
fn cz_only_child_scores_exactly_three_real_family_members() {
    let farm = Farm::new();
    let inventory = Inventory::new();
    let owned = [only_child()];
    for family_members in 2..=5 {
        let players = [cards::ScorePlayerContext {
            hand_size: 0,
            family_members,
            external_crops: Inventory::new(),
            worked_people_in_round14: 0,
            goods_harvested_in_round14: 0,
            mastermind_bonus_icon_plays: 0,
            farm: &farm,
            inventory: &inventory,
            housing: &[],
            owned_cards: &owned,
            played_cards: &[],
        }];
        let score = cards::evaluate_end_score(
            &cards::ScoreContext {
                players: &players,
                card_animal_states: &[],
            },
            0,
            cards::BaseScore {
                farm: farm.score(&inventory),
                family: 3 * family_members as i32,
                begging: 0,
                animals: 0,
            },
        )
        .unwrap();
        assert_eq!(score.cards, if family_members == 3 { 3 } else { 0 });
    }
}

#[test]
fn cz_beer_festival_requires_three_family_and_pays_one_food() {
    let source = beer_festival();
    let inventory = goods(&[(Good::Food, 1)]);
    for family_members in 2..=5 {
        let result = cards::quote_play(
            source,
            &cards::PlayContext {
                inventory: &inventory,
                owned_cards: &[],
                occupations: 0,
                other_player_occupations: &[],
                farm: cards::FarmFacts {
                    family_members,
                    ..cards::FarmFacts::default()
                },
                occupation_food_cost: None,
                round: 8,
            },
            CostChoice::Resources,
        );
        if family_members < 3 {
            assert!(matches!(result, Err(cards::CardError::PrerequisiteNotMet)));
        } else {
            assert_eq!(result.unwrap().pay, inventory);
        }
    }
}

#[test]
fn cz_beer_festival_bakes_immediately_and_caps_food_points() {
    let source = beer_festival();
    assert_eq!(
        cards::on_play(source, 8).unwrap(),
        vec![cards::Effect::BakeOpportunity { source }]
    );
    for amount in 0..=12 {
        assert_eq!(
            cards::score(source, &goods(&[(Good::Food, amount)])).unwrap(),
            (amount / 3).min(3) as i32
        );
    }
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("cz-food-{}", game.ledger.len()), command)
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
                |choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                },
            )
    } else {
        game.recommend().expect("short card play can continue")
    };
    apply(game, command);
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..120 {
        if condition(game) {
            return;
        }
        progress(game);
    }
    panic!("short card play did not reach its boundary");
}
fn activate(game: &mut Game, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &goods(&[
                (Good::Food, 30),
                (Good::Wood, 30),
                (Good::Clay, 30),
                (Good::Reed, 30),
                (Good::Stone, 30),
            ]),
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}

#[test]
fn cz_only_child_guest_and_reed_resident_do_not_change_family_score() {
    let mut game = Game::new(0, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![only_child()], vec![], vec![], vec![], vec![]]).unwrap();
    activate(&mut game, only_child());
    game.state.players[0].workers.push(None);
    game.state.players[0].guest_workers.push(GuestWorker {
        use_decision: worker_availability::GuestUseDecision::Accepted,
        timing: GuestPlacementTiming::Ordinary,
        round: 1,
        space: None,
    });
    game.state.players[0].guest_workers.push(GuestWorker {
        use_decision: worker_availability::GuestUseDecision::Accepted,
        timing: GuestPlacementTiming::RoomResident {
            activation_event_id: 100,
        },
        round: 1,
        space: None,
    });
    game.state.players[0].reed_hut_resident = Some(ReedHutResident {
        activation_event_id: 101,
        space: None,
    });
    assert_eq!(game.calculate_outcome().scores[0].cards, 3);
    game.state.players[0].workers.pop();
    assert_eq!(game.calculate_outcome().scores[0].cards, 0);
}

#[test]
fn cz_only_child_normal_deal_receipt_save_retry_undo_and_record() {
    let source = only_child();
    let seed = (0..300)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::E, Deck::Cz], None)
                .unwrap()
                .hands[0]
                .contains(&source)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap();
    let initial = game.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ChooseCard {card,..} if *card == source))
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::ChooseCard {
        player: 0,
        card: source,
        cost: CostChoice::Resources,
    };
    let transition = game.apply("normal-only-child", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-only-child", command.clone()).unwrap(),
        transition
    );
    assert_eq!(
        restored.apply("normal-only-child", command).unwrap(),
        transition
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    until(&mut restored, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game == restored, "restored card play must converge");
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 2), (Good::Wood, 3)])
    );
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "normal-deal record must reproduce the completed play"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == initial.state,
        "Undo must restore the initial state"
    );
    assert!(
        game.record() == initial.record(),
        "Undo must restore the record"
    );
}

#[test]
fn cz_beer_festival_successful_payment_opens_real_baking() {
    let mut game = Game::new(0, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![beer_festival()], vec![], vec![], vec![], vec![]]).unwrap();
    activate(&mut game, CardId::Fireplace2);
    let cell = game.state.players[0].farm.legal_room_cells()[0];
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap()
        .0;
    game.state.players[0].workers.push(None);
    game.state.players[0].inventory = goods(&[(Good::Food, 1), (Good::Grain, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ChooseCard{card,..} if *card==beer_festival()))
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: beer_festival(),
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| game.baking_observation().is_some());
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::BeginBake {
                    card: CardId::Fireplace2,
                    units: 1,
                    ..
                }
            )
        })
        .expect("one grain can bake through the actual Fireplace");
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
    assert_eq!(game.calculate_outcome().scores[0].cards, 1);
}

fn add_room(game: &mut Game) {
    let cell = game.state.players[0].farm.legal_room_cells()[0];
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap()
        .0;
}

fn interaction_fixture(owned: &[CardId], hand: &[CardId], family: usize) -> Game {
    let mut game = Game::new(107_015, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        if player == 0 {
            owned
                .iter()
                .chain(hand)
                .copied()
                .filter(|card| cards::metadata(*card).kind != cards::CardKind::MajorImprovement)
                .collect()
        } else {
            vec![]
        }
    }))
    .unwrap();
    game.state.players[0].workers.resize(family, None);
    while game.state.players[0].farm.family_room_count() < family {
        add_room(&mut game);
    }
    for &card in owned {
        activate(&mut game, card);
    }
    game.state.players[0].inventory.clear();
    game
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.timing_frames.is_empty()
        && game.state.baking.is_none()
}

fn play_minor(game: &mut Game, card: CardId) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let choice = Command::ChooseCard {
        player: 0,
        card,
        cost: CostChoice::Resources,
    };
    until(game, |game| game.legal_actions().contains(&choice));
    apply(game, choice);
}

fn food_receipts(game: &Game, card: CardId) -> (usize, u32) {
    let amounts = game.state.lifecycle_trace.iter().filter_map(|event| {
        if event.boundary.is_some() || event.actor != Some(0) {
            return None;
        }
        match &event.result {
            Some(rounds::LifecycleResult::AbilityReceipt { source, goods, .. })
                if source.card() == card =>
            {
                goods.get(&Good::Food).copied()
            }
            _ => None,
        }
    });
    amounts.fold((0, 0), |(count, sum), amount| (count + 1, sum + amount))
}

#[test]
fn cz_family_food_reed_hut_admission_changes_real_family_prerequisite_and_score() {
    for initial_family in [2, 3] {
        let mut game = interaction_fixture(
            &[only_child(), CardId::ChildProdigy],
            &[CardId::ReedHut, beer_festival()],
            initial_family,
        );
        add_room(&mut game);
        game.state.players[0].inventory =
            goods(&[(Good::Food, 3), (Good::Wood, 3), (Good::Reed, 4)]);
        play_minor(&mut game, CardId::ReedHut);
        until(&mut game, settled);
        assert!(game.state.players[0].reed_hut_resident.is_some());
        assert_eq!(game.state.players[0].workers.len(), initial_family);
        assert_eq!(
            !game
                .card_choices_for_card_at(0, "starting_player", beer_festival())
                .is_empty(),
            initial_family >= 3
        );
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            1 + if initial_family == 3 { 3 } else { 0 }
        );

        game.state.current_player = Some(0);
        crate::set_current_round_space_for_test(&mut game, "family_growth_then_minor");
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "family_growth_then_minor".into(),
            },
        );
        let admission = Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::ReedHutResident,
        };
        until(&mut game, |game| game.legal_actions().contains(&admission));
        apply(&mut game, admission);
        let beer = Command::ChooseCard {
            player: 0,
            card: beer_festival(),
            cost: CostChoice::Resources,
        };
        for _ in 0..300 {
            assert!(game.timing_observation().is_none_or(|timing| {
                timing
                    .choices
                    .iter()
                    .all(|choice| choice.source_card != CardId::ChildProdigy)
            }));
            if game.legal_actions().contains(&beer) {
                break;
            }
            progress(&mut game);
        }
        assert!(game.legal_actions().contains(&beer));
        assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
        assert_eq!(game.state.players[0].workers.len(), initial_family + 1);
        assert!(game.state.players[0].newborns.contains(&initial_family));
        assert!(game.state.players[0].reed_hut_resident.is_none());
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            1 + if initial_family == 2 { 3 } else { 0 }
        );
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|event| {
                    event.stage == Stage::FamilyGrowBody
                        && event.family.as_ref().is_some_and(|fact| {
                            fact.reed_hut_admission.is_some() && fact.offspring_count() == 0
                        })
                })
                .count(),
            1
        );
        apply(&mut game, Command::FinishAction { player: 0 });
        until(&mut game, settled);
        assert!(game.state.players[0].newborns.contains(&initial_family));
    }
}

#[test]
fn cz_beer_festival_can_follow_growth_with_a_newborn_and_decline_baking() {
    let mut game = interaction_fixture(&[CardId::Fireplace2], &[beer_festival()], 2);
    add_room(&mut game);
    game.state.players[0].inventory = goods(&[(Good::Food, 1), (Good::Grain, 1)]);
    assert!(
        game.card_choices_for_card_at(0, "starting_player", beer_festival())
            .is_empty()
    );
    crate::set_current_round_space_for_test(&mut game, "family_growth_then_minor");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_then_minor".into(),
        },
    );
    let beer = Command::ChooseCard {
        player: 0,
        card: beer_festival(),
        cost: CostChoice::Resources,
    };
    until(&mut game, |game| game.legal_actions().contains(&beer));
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert!(game.state.players[0].newborns.contains(&2));
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::FamilyGrowBody
            && event.family.as_ref().is_some_and(|fact| {
                fact.before_count == 2 && fact.after_count == 3 && fact.reed_hut_admission.is_none()
            })
    }));
    apply(&mut game, beer);
    until(&mut game, |game| game.baking_observation().is_some());
    let bake = game.baking_observation().unwrap();
    assert_eq!(
        bake.source,
        BakingSource::Card {
            card: beer_festival()
        }
    );
    assert!(bake.operation.is_none() && bake.may_decline);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
    apply(&mut game, Command::FinishBake { player: 0 });
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&beer_festival())
    );
    assert_eq!(game.calculate_outcome().scores[0].cards, 1);
}

#[test]
fn cz_beer_festival_real_baking_rewards_once_and_declining_rewards_nothing() {
    for bake in [true, false] {
        let mut game = interaction_fixture(
            &[
                CardId::Fireplace2,
                CardId::Millstone,
                CardId::MasterBaker,
                CardId::BreadSeller,
            ],
            &[beer_festival()],
            3,
        );
        game.state.players[0].inventory = goods(&[(Good::Food, 1), (Good::Grain, 1)]);
        play_minor(&mut game, beer_festival());
        until(&mut game, |game| game.baking_observation().is_some());
        let offer = game.baking_observation().unwrap();
        assert_eq!(
            offer.source,
            BakingSource::Card {
                card: beer_festival()
            }
        );
        assert!(offer.operation.is_none());
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        if bake {
            let command = game
                .legal_actions()
                .into_iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::BeginBake {
                            card: CardId::Fireplace2,
                            units: 1,
                            ..
                        }
                    )
                })
                .expect("Beer Festival offers the owned Fireplace recipe");
            apply(&mut game, command);
            until(&mut game, |game| {
                game.baking_observation()
                    .is_some_and(|baking| baking.baked_grain == 1)
            });
        }
        apply(&mut game, Command::FinishBake { player: 0 });
        until(&mut game, settled);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            if bake { 6 } else { 0 }
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            u32::from(!bake)
        );
        for (card, amount) in [
            (CardId::Millstone, 2),
            (CardId::MasterBaker, 1),
            (CardId::BreadSeller, 1),
        ] {
            assert_eq!(
                food_receipts(&game, card),
                if bake { (1, amount) } else { (0, 0) },
                "actual Food receipts for {card:?} after bake={bake}"
            );
        }
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            if bake { 3 } else { 1 }
        );
    }
}

fn enter_final_scoring(game: &mut Game) {
    assert!(settled(game));
    game.state.round = 14;
    game.state.phase = Phase::RoundEnd;
    game.state.current_player = None;
    let operation = game.operation("final-scoring", None).unwrap();
    for (boundary, effect) in [
        (Some(Boundary::Start), rounds::LifecycleEffect::None),
        (None, rounds::LifecycleEffect::Score),
        (Some(Boundary::End), rounds::LifecycleEffect::None),
    ] {
        game.state.lifecycle.push_back(rounds::LifecycleStep::new(
            Phase::RoundEnd,
            14,
            &operation,
            boundary,
            None,
            effect,
        ));
    }
}

#[test]
fn cz_beer_festival_final_score_uses_food_after_actual_hide_farmer_payment() {
    for food in [3, 6, 9] {
        let mut game = interaction_fixture(&[CardId::HideFarmer, beer_festival()], &[], 3);
        game.state.players[0].inventory = goods(&[(Good::Food, food)]);
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            i64::from(food / 3)
        );
        enter_final_scoring(&mut game);
        until(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::HideFarmer)
            })
        });
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::HideFarmer)
            .unwrap()
            .key;
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::PayUnusedCells { amount: 1 },
            },
        );
        until(&mut game, |game| game.outcome().is_some() && settled(game));
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food),
            Some(&(food - 1))
        );
        assert_eq!(
            game.outcome().unwrap().scores[0].cards,
            i64::from((food - 1) / 3)
        );
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|event| {
                    event.boundary.is_none()
                        && event.actor == Some(0)
                        && event.operation.target == "goods-pay"
                        && matches!(&event.subject,
                        Some(rounds::LifecycleSubject::AbilityPayment { source, .. })
                        if source.card() == CardId::HideFarmer)
                        && matches!(&event.result,
                        Some(rounds::LifecycleResult::Payment { goods: paid })
                        if paid == &goods(&[(Good::Food, 1)]))
                })
                .count(),
            1
        );
    }
}

#[test]
fn cz_beer_festival_does_not_score_food_stored_by_actual_lederhosen_conversion() {
    let mut game = interaction_fixture(
        &[
            CardId::Woodcutter,
            CardId::WellBuilder,
            CardId::ClayMixer,
            CardId::Lederhosen,
            CardId::Fireplace2,
            beer_festival(),
        ],
        &[],
        3,
    );
    game.state.players[0].inventory = goods(&[(Good::Sheep, 1)]);
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&Good::Sheep))
        .unwrap();
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index,
            units: 1,
        },
    );
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
    let stored = game
        .state
        .card_animal_states
        .iter()
        .find(|state| state.source.card() == CardId::Lederhosen)
        .expect("actual sheep cooking creates Lederhosen storage");
    assert!(matches!(&stored.holding,
            card_animals::CardAnimalHolding::StoredGoods { goods: stored }
            if stored == &goods(&[(Good::Food, 1)])));
    enter_final_scoring(&mut game);
    until(&mut game, |game| game.outcome().is_some() && settled(game));
    assert_eq!(game.outcome().unwrap().scores[0].cards, 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
}
