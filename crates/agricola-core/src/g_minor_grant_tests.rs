use super::*;
use crate::farm::{CellId, Crop, FarmPlan, Planting};

#[track_caller]
fn apply(game: &mut Game, command: Command) {
    let summary = format!("{command:?}");
    game.apply(&format!("g-grant-{}", game.ledger.len()), command)
        .unwrap_or_else(|error| panic!("{summary}: {error}"));
}

fn progress(game: &mut Game) {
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
        legal
            .iter()
            .find(|command| matches!(command, Command::FinishAction { .. } | Command::Advance))
            .cloned()
            .or_else(|| {
                [
                    "day_laborer",
                    "fishing",
                    "reed_bank",
                    "clay_pit",
                    "forest",
                    "p5_wood_4",
                    "p5_reed_stone_wood",
                ]
                .into_iter()
                .find_map(|space| {
                    legal.iter().find(|command| {
                        matches!(command, Command::Place { space: actual, .. } if actual == space)
                    })
                })
                .cloned()
            })
            .or_else(|| game.recommend())
            .expect("the bounded G grant route can continue")
    };
    apply(game, command);
}

#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..500 {
        if stop(game) {
            return;
        }
        progress(game);
    }
    panic!(
        "G grant route exceeded its bound at round {}, phase {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn card_choice(game: &Game) -> bool {
    game.state
        .pending
        .as_ref()
        .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        && game.state.lifecycle.is_empty()
}

#[test]
fn g_minor_grants_define_food_cost_left_pass_and_distinct_actions() {
    for numeric in [108074, 108086] {
        let card = CardId::try_from(numeric).unwrap();
        let definition = cards::card(card).expect("the G passing minor executes");
        assert_eq!(definition.kind, cards::CardKind::MinorImprovement);
        assert_eq!(
            definition.cost,
            cards::CardCost::Resources {
                goods: goods(&[(Good::Food, 1)])
            }
        );
        assert_eq!(
            definition.play_disposition,
            cards::PlayDisposition::PassLeft
        );
        assert_eq!(definition.printed_points, 0);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        let effects = cards::on_play(card, 1).unwrap();
        let [
            cards::Effect::ImmediateAction {
                source,
                action,
                optional,
            },
        ] = effects.as_slice()
        else {
            panic!("the passing minor grants one immediate action");
        };
        assert_eq!(*source, card);
        assert!(!optional);
        if numeric == 108074 {
            assert_eq!(
                action,
                &cards::GrantedAction::PlayMajorImprovement { major_food_cost: 0 }
            );
        } else {
            assert_eq!(
                action,
                &cards::GrantedAction::Sow {
                    maximum_plantings: None,
                    crop: None,
                }
            );
        }
    }
}

#[test]
fn g_extra_effort_normal_hand_grants_only_paid_majors_and_replays_before_undo() {
    let card = CardId::try_from(108074).unwrap();
    cards::card(card).expect("Extra Effort executes before its normal hand route");
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..500)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&card)
        })
        .expect("a bounded E/G deal contains Extra Effort");
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_clay_3".into(),
        },
    );
    until(&mut game, |game| {
        game.state.current_player == Some(0) && settled(game)
    });
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    until(&mut game, card_choice);
    let command = Command::ChooseCard {
        player: 0,
        card,
        cost: CostChoice::Resources,
    };
    let accepted = game.apply("extra-effort-play", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("extra-effort-play", command).unwrap(), accepted);
    assert!(game == once, "same-ID card retry changed the complete game");
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::BeginImmediateGrantedAction { .. }
            )
        })
    });
    let mut queued = snapshot(&game);
    until(&mut queued, |game| has_card(game, CardId::Fireplace2));
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Fireplace2,
                    ..
                }
            )
        })
    });
    assert!(
        queued == game,
        "queued grant snapshot diverged at the open child"
    );
    assert_source_held(&game, card);
    reject(
        &mut game,
        "mandatory-major-cannot-finish",
        Command::FinishAction { player: 0 },
    );
    let nonmajor = *game
        .state
        .card_table
        .hand(0)
        .unwrap()
        .iter()
        .find(|&&candidate| candidate != card)
        .unwrap();
    reject(
        &mut game,
        "major-cannot-play-nonmajor",
        Command::ChooseCard {
            player: 0,
            card: nonmajor,
            cost: CostChoice::Resources,
        },
    );
    let choices = game.legal_actions();
    assert!(
        choices
            .iter()
            .filter_map(|command| match command {
                Command::ChooseCard { card, .. } => Some(*card),
                _ => None,
            })
            .all(|candidate| cards::metadata(candidate).kind == cards::CardKind::MajorImprovement)
    );
    let mut restored = snapshot(&game);
    assert!(restored == game, "snapshot changed the live major grant");
    for branch in [&mut game, &mut restored] {
        apply(
            branch,
            Command::ChooseCard {
                player: 0,
                card: CardId::Fireplace2,
                cost: CostChoice::Resources,
            },
        );
        until(branch, |game| at_disposition(game, card));
        assert!(
            game_has_source(branch, card),
            "the instruction source passed before its child finished"
        );
        assert!(!branch.state.card_table.hand(1).unwrap().contains(&card));
        apply(branch, Command::Advance);
        until(branch, settled);
    }
    assert!(restored == game, "restored major purchase diverged");
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    assert!(game.state.card_table.hand(1).unwrap().contains(&card));
    game.validate().unwrap();
    assert_replay(&game);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "the last real undo did not restore the placement boundary"
    );
}

#[test]
fn g_itinerant_laborers_consumes_inventory_seed_then_passes_left() {
    let card = CardId::try_from(108086).unwrap();
    cards::card(card).expect("Itinerant Laborers executes before its sowing route");
    let mut game = Game::new(17, 0).unwrap();
    game.state.card_table = CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
    let cell = CellId::try_from(2).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Plow {
            cells: vec![cell],
            source: crate::PlowSource::Ordinary,
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Food, 2), (Good::Grain, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, card_choice);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
    let planting = vec![Planting {
        site: cell.into(),
        crop: Crop::Grain,
    }];
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseFarm { plan: FarmPlan::Sow { plantings }, .. } if *plantings == planting)
        })
    });
    let command = game.legal_actions().into_iter().find(|command| {
        matches!(command, Command::ChooseFarm { plan: FarmPlan::Sow { plantings }, .. } if *plantings == planting)
    }).unwrap();
    apply(&mut game, command);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert_eq!(
        game.state.players[0].farm.planted_field_count(Crop::Grain),
        1
    );
    assert_eq!(
        game.state.players[0]
            .farm
            .field_stacks(cell)
            .iter()
            .map(|stack| stack.count)
            .collect::<Vec<_>>(),
        vec![3]
    );
    assert!(game.state.card_table.hand(1).unwrap().contains(&card));
}

fn has_card(game: &Game, card: CardId) -> bool {
    game.legal_actions().iter().any(|command| matches!(command, Command::ChooseCard { card: candidate, .. } if *candidate == card))
}

fn game_has_source(game: &Game, card: CardId) -> bool {
    game.state
        .card_table
        .active_owned(0)
        .unwrap()
        .contains(&card)
}

fn at_disposition(game: &Game, card: CardId) -> bool {
    game.state.lifecycle.is_empty()
        && game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::CardDisposition
                && pending
                    .card_play
                    .as_ref()
                    .is_some_and(|play| play.card() == card)
        })
}

fn assert_source_held(game: &Game, card: CardId) {
    let child = game.state.pending.as_ref().unwrap();
    assert!(matches!(
        child.completion,
        PendingCompletion::ImmediateCardEffect { optional: false }
    ));
    let parent = child.suspended_pending.as_ref().unwrap();
    assert_eq!(parent.card_play.as_ref().unwrap().card(), card);
    let activation = parent.card_event_id.unwrap();
    assert_eq!(child.action_operation().parent_event_id, Some(activation));
    assert_eq!(
        game.state.card_table.activation(card).unwrap().event_id,
        activation
    );
    assert!(game_has_source(game, card));
    assert!(!game.state.card_table.hand(1).unwrap().contains(&card));
}

fn snapshot(game: &Game) -> Game {
    let current = serde_json::to_value(game).unwrap();
    let restored: Game = serde_json::from_value(current).unwrap();
    restored.validate().unwrap();
    assert!(restored == *game, "snapshot changed the complete game");
    restored
}

fn assert_replay(game: &Game) {
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "public replay changed raw State"
    );
    assert_eq!(replay.record(), record);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        let mut replayed = replay.game().observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        replayed.undo_available_for = None;
        replayed.undo_barrier_warning = None;
        assert!(
            serde_json::to_value(live).unwrap() == serde_json::to_value(replayed).unwrap(),
            "viewer {viewer}: replay changed the observation"
        );
    }
}

fn reject(game: &mut Game, id: &str, command: Command) {
    let before = game.clone();
    assert!(
        game.apply(id, command).is_err(),
        "{id}: invalid choice was accepted"
    );
    assert!(
        *game == before,
        "{id}: rejected choice changed the complete game"
    );
}

fn activate(game: &mut Game, owner: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            owner,
            card,
            &game.state.players[owner].inventory,
            CostChoice::Resources,
            game.card_play_conditions(owner, fee),
            game.state.round,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(owner);
    game.state
        .card_table
        .commit_play_with_farm(ready, activation, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}

fn fixture(card: CardId, active: &[CardId], hand: &[CardId], stock: Inventory) -> Game {
    let mut game = Game::new(317, 0).unwrap();
    let mut cards = vec![card];
    cards.extend(
        active
            .iter()
            .copied()
            .filter(|&source| cards::metadata(source).kind != cards::CardKind::MajorImprovement),
    );
    cards.extend_from_slice(hand);
    game.state.card_table = CardTable::new([cards, vec![], vec![], vec![], vec![]]).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 30),
            (Good::Wood, 30),
            (Good::Clay, 30),
            (Good::Reed, 30),
            (Good::Stone, 30),
        ]);
    }
    if active.contains(&CardId::Scarecrow) {
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                cells: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
                source: PlowSource::Ordinary,
            })
            .unwrap()
            .0;
    }
    for &source in active {
        activate(&mut game, 0, source);
    }
    game.state.players[0].inventory = stock;
    game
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
    until(game, card_choice);
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
}

fn choose(game: &mut Game, card: CardId, cost: CostChoice) {
    until(game, |game| {
        game.legal_actions().contains(&Command::ChooseCard {
            player: 0,
            card,
            cost: cost.clone(),
        })
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card,
            cost,
        },
    );
}

fn assert_passed(game: &Game, card: CardId) {
    assert!(game.state.card_table.hand(1).unwrap().contains(&card));
    assert!(!game_has_source(game, card));
    assert!(game.state.card_table.activation(card).is_none());
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::CardDisposition
                && event.card.as_ref().is_some_and(|fact| fact.card == card))
            .count(),
        1
    );
}

#[test]
fn g_extra_effort_no_affordable_major_or_empty_supply_creates_no_child() {
    for empty in [false, true] {
        let card = CardId::ExtraEffort;
        let mut game = fixture(
            card,
            &[],
            &[],
            if empty {
                goods(&[(Good::Food, 1), (Good::Clay, 10)])
            } else {
                goods(&[(Good::Food, 1)])
            },
        );
        if empty {
            for major in CardId::MAJORS {
                activate(&mut game, 1, major);
            }
            assert!(game.state.card_table.major_supply().is_empty());
        }
        play_minor(&mut game, card);
        until(&mut game, |game| {
            assert!(
                game.state.pending.as_ref().is_none_or(|pending| !matches!(
                    pending.completion,
                    PendingCompletion::ImmediateCardEffect { .. }
                )),
                "an unavailable major instruction opened an empty child"
            );
            settled(game)
        });
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_passed(&game, card);
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|event| event.stage == Stage::CardBody)
                .count(),
            1
        );
    }
}

#[test]
fn g_extra_effort_schoolhouse_keeps_major_slot_mandatory_and_pays_occupation_fee() {
    let card = CardId::ExtraEffort;
    let mut game = fixture(
        card,
        &[CardId::Schoolhouse],
        &[CardId::Woodcutter],
        goods(&[(Good::Food, 2)]),
    );
    play_minor(&mut game, card);
    until(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::UseSchoolhouse { player: 0 })
    });
    assert_source_held(&game, card);
    reject(
        &mut game,
        "school-major-is-mandatory",
        Command::FinishAction { player: 0 },
    );
    apply(&mut game, Command::UseSchoolhouse { player: 0 });
    choose(&mut game, CardId::Woodcutter, CostChoice::Resources);
    until(&mut game, settled);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    let fact = game
        .state
        .trace
        .iter()
        .find_map(|event| {
            (event.stage == Stage::CardBody)
                .then_some(event.card.as_ref())
                .flatten()
                .filter(|fact| fact.card == CardId::Woodcutter)
        })
        .unwrap();
    assert_eq!(fact.payment, goods(&[(Good::Food, 1)]));
    assert_eq!(
        fact.school_replacement.unwrap().opportunity,
        cards::ImprovementOpportunity::Major { major_food_cost: 0 }
    );
    assert_passed(&game, card);
}

#[test]
fn g_extra_effort_salesman_cannot_widen_the_nested_major_permission() {
    let card = CardId::ExtraEffort;
    let mut game = fixture(
        card,
        &[CardId::TravelingSalesman],
        &[CardId::Spices],
        goods(&[(Good::Food, 2), (Good::Clay, 3)]),
    );
    play_minor(&mut game, card);
    until(&mut game, |game| has_card(game, CardId::Fireplace2));
    assert_source_held(&game, card);
    let replacement = Command::ChooseImprovementReplacement {
        player: 0,
        opportunity_index: 0,
    };
    assert!(!game.legal_actions().contains(&replacement));
    reject(&mut game, "salesman-cannot-widen-major", replacement);
    reject(
        &mut game,
        "salesman-cannot-play-minor",
        Command::ChooseCard {
            player: 0,
            card: CardId::Spices,
            cost: CostChoice::Resources,
        },
    );
    choose(&mut game, CardId::Fireplace2, CostChoice::Resources);
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Spices)
    );
    assert_passed(&game, card);
}

#[test]
fn g_extra_effort_merchant_repeats_only_major_and_additional_leaf_does_not_recurse() {
    let card = CardId::ExtraEffort;
    let mut game = fixture(
        card,
        &[CardId::Merchant],
        &[CardId::Spices],
        goods(&[(Good::Food, 4), (Good::Clay, 10)]),
    );
    play_minor(&mut game, card);
    choose(&mut game, CardId::Fireplace2, CostChoice::Resources);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Merchant)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Merchant)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| has_card(game, CardId::Fireplace3));
    let action = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .granted_action
        .as_ref()
        .unwrap()
        .base_action();
    assert!(
        matches!(action, cards::GrantedAction::AdditionalImprovementSequence { opportunities, index: 0 } if *opportunities == vec![cards::ImprovementOpportunity::Major { major_food_cost: 0 }])
    );
    assert!(!has_card(&game, CardId::Spices));
    choose(&mut game, CardId::Fireplace3, CostChoice::Resources);
    until(&mut game, |game| {
        assert!(
            game.timing_observation().is_none_or(|timing| timing
                .choices
                .iter()
                .all(|choice| choice.source_card != CardId::Merchant)),
            "the additional major generated another Merchant offer"
        );
        at_disposition(game, card)
    });
    assert!(game_has_source(&game, card));
    apply(&mut game, Command::Advance);
    until(&mut game, settled);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 2), (Good::Clay, 5)])
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace3)
    );
    assert_passed(&game, card);
}

#[test]
fn g_extra_effort_uses_ordinary_fireplace_exchange_and_major_discount() {
    for exchange in [true, false] {
        let card = CardId::ExtraEffort;
        let (active, stock, major, cost) = if exchange {
            (
                CardId::Fireplace2,
                goods(&[(Good::Food, 1)]),
                CardId::CookingHearth4,
                CostChoice::ReturnImprovement {
                    card: CardId::Fireplace2,
                },
            )
        } else {
            (
                CardId::BakingTray,
                goods(&[(Good::Food, 1), (Good::Clay, 2), (Good::Stone, 1)]),
                CardId::ClayOven,
                CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: goods(&[(Good::Clay, 1)]),
                },
            )
        };
        let mut game = fixture(card, &[active], &[], stock);
        play_minor(&mut game, card);
        choose(&mut game, major, cost);
        until(&mut game, settled);
        assert!(game.state.card_table.owned(0).unwrap().contains(&major));
        assert!(game.state.players[0].inventory.is_empty());
        let fact = game
            .state
            .trace
            .iter()
            .find_map(|event| {
                (event.stage == Stage::CardBody)
                    .then_some(event.card.as_ref())
                    .flatten()
                    .filter(|fact| fact.card == major)
            })
            .unwrap();
        if exchange {
            assert_eq!(fact.return_cards, vec![CardId::Fireplace2]);
            assert!(fact.payment.is_empty());
            assert!(
                game.state
                    .card_table
                    .major_supply()
                    .contains(&CardId::Fireplace2)
            );
        } else {
            assert_eq!(fact.payment, goods(&[(Good::Clay, 2), (Good::Stone, 1)]));
        }
        assert_passed(&game, card);
    }
}

#[test]
fn g_itinerant_laborers_ordinary_sowing_includes_card_field_and_fieldsman_bonus() {
    let card = CardId::ItinerantLaborers;
    let mut game = fixture(
        card,
        &[CardId::Woodcutter, CardId::Fieldsman, CardId::Beanfield],
        &[],
        goods(&[(Good::Food, 2), (Good::Vegetable, 1)]),
    );
    play_minor(&mut game, card);
    let plan = FarmPlan::Sow {
        plantings: vec![Planting {
            site: SowSite::Card {
                card: CardId::Beanfield,
                slot: 0,
            },
            crop: Crop::Vegetable,
        }],
    };
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseFarm { plan: candidate, .. } if *candidate == plan))
    });
    assert_source_held(&game, card);
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: candidate, .. } if *candidate == plan)).unwrap();
    apply(&mut game, command);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    let stack = &game.state.players[0].card_crops.stacks()[&CardId::Beanfield][&0];
    assert_eq!(stack.crop, Crop::Vegetable);
    assert_eq!(stack.count, 4);
    assert_eq!(
        game.state.players[0]
            .farm
            .planted_field_count(Crop::Vegetable),
        0
    );
    assert_passed(&game, card);
}

#[test]
fn g_itinerant_laborers_scarecrow_pays_two_seeds_and_adds_bonuses_to_both_stacks() {
    let card = CardId::ItinerantLaborers;
    let mut game = fixture(
        card,
        &[
            CardId::Woodcutter,
            CardId::ClayMixer,
            CardId::Scarecrow,
            CardId::PlanterBox,
        ],
        &[],
        goods(&[(Good::Food, 2), (Good::Grain, 2), (Good::Wood, 1)]),
    );
    play_minor(&mut game, card);
    let cell = CellId::try_from(2).unwrap();
    let plan = FarmPlan::SowWithScarecrow {
        plantings: vec![Planting {
            site: cell.into(),
            crop: Crop::Grain,
        }],
        cell,
        smallholder: false,
    };
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseFarm { plan: candidate, .. } if *candidate == plan))
    });
    assert_source_held(&game, card);
    reject(
        &mut game,
        "mandatory-sow-cannot-finish",
        Command::FinishAction { player: 0 },
    );
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: candidate, .. } if *candidate == plan)).unwrap();
    apply(&mut game, command);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert_eq!(
        game.state.players[0].farm.planted_field_count(Crop::Grain),
        1
    );
    assert_eq!(
        game.state.players[0]
            .farm
            .planted_crop_stack_count(Crop::Grain),
        2
    );
    assert_eq!(
        game.state.players[0]
            .farm
            .field_stacks(cell)
            .iter()
            .map(|stack| stack.count)
            .collect::<Vec<_>>(),
        vec![5, 5]
    );
    assert_passed(&game, card);
}

#[test]
fn g_itinerant_laborers_without_field_or_seed_creates_no_sowing_child() {
    for field in [false, true] {
        let card = CardId::ItinerantLaborers;
        let mut game = fixture(
            card,
            &[],
            &[],
            if field {
                goods(&[(Good::Food, 1)])
            } else {
                goods(&[(Good::Food, 1), (Good::Grain, 1)])
            },
        );
        if field {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    cells: vec![CellId::try_from(2).unwrap()],
                    source: PlowSource::Ordinary,
                })
                .unwrap()
                .0;
        }
        play_minor(&mut game, card);
        until(&mut game, |game| {
            assert!(
                game.state.pending.as_ref().is_none_or(|pending| !matches!(
                    pending.completion,
                    PendingCompletion::ImmediateCardEffect { .. }
                )),
                "infeasible sowing opened an empty child"
            );
            settled(game)
        });
        assert_eq!(
            game.state.players[0]
                .farm
                .planted_crop_stack_count(Crop::Grain),
            0
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            u32::from(!field)
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_passed(&game, card);
    }
}

fn merchant_school_occupation(occupation: CardId) -> Game {
    let card = CardId::ExtraEffort;
    let mut game = fixture(
        card,
        &[CardId::Merchant, CardId::Schoolhouse],
        &[occupation],
        goods(&[(Good::Food, 5), (Good::Clay, 2)]),
    );
    play_minor(&mut game, card);
    choose(&mut game, CardId::Fireplace2, CostChoice::Resources);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Merchant)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Merchant)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::UseSchoolhouse { player: 0 })
    });
    apply(&mut game, Command::UseSchoolhouse { player: 0 });
    choose(&mut game, occupation, CostChoice::Resources);
    game
}

#[test]
fn g_extra_effort_schoolhouse_snitch_can_finish_after_deactivating_its_merchant() {
    let card = CardId::ExtraEffort;
    let mut game = merchant_school_occupation(CardId::Snitch);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Snitch)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Snitch)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::DeactivateOccupation {
                card: CardId::Merchant,
                goods: goods(&[(Good::Food, 5)]),
            },
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::DeactivateOccupation { .. }
            ) && step.event.boundary.is_none()
        })
    });
    apply(&mut game, Command::Advance);
    assert!(
        !game
            .state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Merchant)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Merchant)
    );
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Snitch)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    let fact = game
        .state
        .trace
        .iter()
        .find_map(|event| {
            (event.stage == Stage::CardBody)
                .then_some(event.card.as_ref())
                .flatten()
                .filter(|fact| fact.card == CardId::Snitch)
        })
        .unwrap();
    assert_eq!(
        fact.school_replacement.unwrap().opportunity,
        cards::ImprovementOpportunity::Major { major_food_cost: 0 }
    );
    assert_passed(&game, card);
}

#[test]
fn g_extra_effort_businessman_waits_for_outer_minor_after_nested_major_and_pass() {
    let card = CardId::ExtraEffort;
    let mut game = fixture(
        card,
        &[CardId::Businessman],
        &[],
        goods(&[(Good::Food, 2), (Good::Clay, 6)]),
    );
    play_minor(&mut game, card);
    choose(&mut game, CardId::Fireplace2, CostChoice::Resources);
    until(&mut game, |game| {
        assert!(
            game.timing_observation().is_none_or(|timing| timing
                .choices
                .iter()
                .all(|choice| choice.source_card != CardId::Businessman)),
            "the nested major earned Businessman's outer minor tail"
        );
        at_disposition(game, card)
    });
    assert!(game_has_source(&game, card));
    apply(&mut game, Command::Advance);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Businessman)
        })
    });
    assert_passed(&game, card);
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Businessman)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    choose(&mut game, CardId::Fireplace3, CostChoice::Resources);
    until(&mut game, settled);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 1), (Good::Clay, 1)])
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace3)
    );
    assert_passed(&game, card);
}

#[test]
fn g_extra_effort_schoolhouse_jack_can_finish_after_discarding_its_merchant_in_body() {
    let card = CardId::ExtraEffort;
    let mut game = merchant_school_occupation(CardId::JackOfAllTrades);
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game.state.pending.as_ref().is_some_and(|pending| {
                pending.stage == Stage::CardBody
                    && pending
                        .card_play
                        .as_ref()
                        .is_some_and(|play| play.card() == CardId::JackOfAllTrades)
            })
    });
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Merchant)
    );
    apply(&mut game, Command::Advance);
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Merchant)
    );
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Schoolhouse)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    until(&mut game, settled);
    let fact = game
        .state
        .trace
        .iter()
        .find_map(|event| {
            (event.stage == Stage::CardBody)
                .then_some(event.card.as_ref())
                .flatten()
                .filter(|fact| fact.card == CardId::JackOfAllTrades)
        })
        .unwrap();
    assert_eq!(fact.payment, goods(&[(Good::Food, 1)]));
    assert_eq!(
        fact.school_replacement.unwrap().opportunity,
        cards::ImprovementOpportunity::Major { major_food_cost: 0 }
    );
    assert_passed(&game, card);
}
