use super::*;
use farm::{CellId, FarmPlan, HouseMaterial};
fn cell(id: u8) -> CellId {
    CellId::try_from(id).unwrap()
}

#[test]
fn cz_weekend_worker_matches_printed_occupation_and_normal_fee() {
    let card = CardId::try_from(107002).unwrap();
    let definition = cards::card(card).expect("Weekend Worker executes");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(cards::metadata(card).min_players, Some(1));
    let context = cards::PlayPlanContext {
        owned_cards: &[],
        occupations: 0,
        other_player_occupations: &[],
        farm: cards::FarmFacts::default(),
        occupation_food_cost: Some(2),
        round: 1,
    };
    assert_eq!(
        cards::plan_play(card, &context, cards::CostChoice::Resources)
            .unwrap()
            .pay,
        goods(&[(Good::Food, 2)])
    );
}

#[test]
fn cz_weekend_worker_room_base_keeps_both_materials_and_normal_cost_budgets() {
    for (from, to, expected) in [
        (
            HouseMaterial::Wood,
            HouseMaterial::Clay,
            goods(&[(Good::Wood, 1), (Good::Clay, 2), (Good::Reed, 1)]),
        ),
        (
            HouseMaterial::Clay,
            HouseMaterial::Stone,
            goods(&[(Good::Clay, 1), (Good::Stone, 2), (Good::Reed, 1)]),
        ),
        (
            HouseMaterial::Wood,
            HouseMaterial::Stone,
            goods(&[(Good::Wood, 1), (Good::Stone, 2), (Good::Reed, 1)]),
        ),
    ] {
        assert_eq!(cards::weekend_room_base(from, to).unwrap(), expected)
    }
    assert!(cards::weekend_room_base(HouseMaterial::Stone, HouseMaterial::Clay).is_err());
    let base = cards::weekend_room_base(HouseMaterial::Wood, HouseMaterial::Clay).unwrap();
    let owned = [
        CardId::WeekendWorker,
        CardId::Ladder,
        CardId::FrameBuilder,
        CardId::WoodCarver,
    ];
    let choice = cards::RoomCostChoice::Modified {
        base_card: None,
        substitutions: cards::HouseCostPlan {
            miser: false,
            cat_lover: None,
            spars: None,
            construction_discount: None,
            contractor_resource: None,
            expert_builder: Default::default(),
            designer: None,
            reed: cards::ReedCostPlan::Ordinary,
            frame: Some(cards::FrameMaterial::Clay),
        },
    };
    assert!(
        cards::room_cost_choices_with_base(
            HouseMaterial::Clay,
            &base,
            &owned,
            cards::FrameExchange::PerMaterial
        )
        .unwrap()
        .contains(&choice)
    );
    assert_eq!(
        cards::quote_room_cost_with_base(HouseMaterial::Clay, base.clone(), choice, &owned)
            .unwrap(),
        goods(&[(Good::Wood, 2)])
    );
    assert!(
        cards::quote_room_cost_with_base(
            HouseMaterial::Clay,
            base.clone(),
            cards::RoomCostChoice::Card {
                card: CardId::ClaySupports
            },
            &[CardId::WeekendWorker, CardId::ClaySupports]
        )
        .is_err()
    );
    assert!(
        cards::quote_room_cost_with_base(
            HouseMaterial::Clay,
            base,
            choice,
            &[
                CardId::WeekendWorker,
                CardId::Ladder,
                CardId::FrameBuilder,
                CardId::Bricklayer
            ]
        )
        .is_err()
    );
    assert!(
        cards::room_cost_choices(HouseMaterial::Clay, &[CardId::WeekendWorker])
            .unwrap()
            .iter()
            .all(|c| matches!(c, cards::RoomCostChoice::Ordinary))
    );
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("cz-weekend-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn step(game: &Game) -> Command {
    game.legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::FinishTiming { .. } | Command::FinishAction { .. }
            )
        })
        .unwrap_or_else(|| game.recommend().unwrap())
}
#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_500 {
        if stop(game) {
            return;
        }
        apply(game, step(game));
    }
    panic!(
        "Weekend Worker boundary: round {}, phase {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|p| p.stage)
    );
}
fn own(game: &mut Game, cards: &[CardId]) {
    if cards.contains(&CardId::StrawThatchedRoof) {
        for _ in 0..3 {
            let field = *game.state.players[0]
                .farm
                .legal_field_cells()
                .last()
                .unwrap();
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    cells: vec![field],
                    source: PlowSource::Ordinary,
                })
                .unwrap()
                .0;
        }
        let plantings = game.state.players[0]
            .farm
            .fields()
            .into_iter()
            .map(|field| farm::Planting {
                site: field.into(),
                crop: farm::Crop::Grain,
            })
            .collect();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Sow { plantings })
            .unwrap()
            .0;
    }
    game.state.card_table =
        CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
    for &card in cards {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &goods(&[
                    (Good::Food, 100),
                    (Good::Wood, 100),
                    (Good::Clay, 100),
                    (Good::Stone, 100),
                    (Good::Reed, 100),
                ]),
                cards::CostChoice::Resources,
                game.card_play_conditions(0, Some(0)),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        let farm = game.card_farm_facts(0);
        game.state
            .card_table
            .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
}
fn before_renovation(
    from: HouseMaterial,
    owner: bool,
    extras: &[CardId],
    route: farm::RenovationRoute,
) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    if from == HouseMaterial::Clay {
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Renovate {
                route: farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
    }
    if owner {
        let active: Vec<_> = std::iter::once(CardId::WeekendWorker)
            .chain(extras.iter().copied())
            .collect();
        own(&mut game, &active);
    }
    game.state.players[0].inventory = match (from, route) {
        (_, farm::RenovationRoute::DirectToStone) => {
            goods(&[(Good::Wood, 1), (Good::Stone, 4), (Good::Reed, 2)])
        }
        (HouseMaterial::Wood, _) => goods(&[(Good::Wood, 1), (Good::Clay, 4), (Good::Reed, 2)]),
        _ => goods(&[(Good::Clay, 1), (Good::Stone, 4), (Good::Reed, 2)]),
    };
    if !extras.is_empty() {
        game.state.players[0].inventory = goods(&[
            (Good::Food, 20),
            (Good::Wood, 20),
            (Good::Clay, 20),
            (Good::Stone, 20),
            (Good::Reed, 20),
        ]);
    }
    game.state.round = game
        .scheduled_space_round("renovate_then_improvement")
        .unwrap();
    game.state
        .spaces
        .push(round_space("renovate_then_improvement"));
    game
}
fn start_renovation(game: &mut Game, player: usize, route: farm::RenovationRoute) {
    apply(
        game,
        Command::Place {
            player,
            worker: 0,
            space: "renovate_then_improvement".into(),
        },
    );
    until(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        game,
        Command::ChooseFarm {
            construction_payment: None,
            player,
            plan: FarmPlan::Renovate { route },
            room_costs: vec![],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
        },
    );
}
fn renovation_fixture(from: HouseMaterial, owner: bool) -> Game {
    let mut game = before_renovation(from, owner, &[], farm::RenovationRoute::NextMaterial);
    start_renovation(&mut game, 0, farm::RenovationRoute::NextMaterial);
    game
}
fn offer(game: &mut Game) -> BoundaryKey {
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WeekendWorker)
        })
    });
    game.timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::WeekendWorker)
        .unwrap()
        .key
}
fn accept(game: &mut Game) {
    let key = offer(game);
    apply(game, Command::ChooseEffect { player: 0, key });
    until(game, |game| {
        game.state.lifecycle.is_empty()
            && game.state.pending.as_ref().is_some_and(|pending| {
                pending.player == 0
                    && pending.space == "farm_grant"
                    && pending.stage == Stage::ActionChoice
            })
    });
}
fn room(game: &Game, cost: cards::RoomCostChoice) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![game.state.players[0].farm.legal_room_cells()[0]],
            stables: vec![],
        },
        room_costs: vec![cost],
        renovation_cost: None,
        wood_carver: None,
        decline_hedge_keeper: false,
    }
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}
fn finish(game: &mut Game) {
    until(game, settled);
}
fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("invalid-weekend", command).is_err());
    assert_eq!(*game, before, "failed room operation must be atomic");
}
fn deactivate_worker(game: &mut Game) {
    let event = game
        .state
        .card_table
        .activation(CardId::WeekendWorker)
        .unwrap()
        .event_id;
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, CardId::WeekendWorker, event, cause)
        .unwrap();
}

#[test]
fn cz_weekend_worker_successful_renovation_grants_exactly_one_paid_new_material_room() {
    for from in [HouseMaterial::Wood, HouseMaterial::Clay] {
        let mut game = renovation_fixture(from, true);
        until(&mut game, |g| {
            g.timing_observation().is_some_and(|t| {
                t.choices
                    .iter()
                    .any(|c| c.source_card == CardId::WeekendWorker)
            })
        });
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|c| c.source_card == CardId::WeekendWorker)
            .unwrap()
            .key;
        let to = game.state.players[0].farm.material();
        assert_ne!(from, to);
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.space == "farm_grant" && p.stage == Stage::ActionChoice)
        });
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(saved, game);
        let build = Command::ChooseFarm {
            construction_payment: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![cell(2)],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
        };
        let mut stale = game.clone();
        stale.state.card_table = CardTable::new([vec![], vec![], vec![], vec![], vec![]]).unwrap();
        let before = stale.clone();
        assert!(stale.apply("expired-weekend-room", build.clone()).is_err());
        assert_eq!(stale, before);
        let bad = Command::ChooseFarm {
            construction_payment: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![cell(2), cell(6)],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary; 2],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
        };
        assert!(game.apply("two-weekend-rooms", bad).is_err());
        let id = format!("cz-weekend-{}", game.ledger.len());
        let receipt = game.apply(&id, build.clone()).unwrap();
        assert_eq!(game.apply(&id, build.clone()).unwrap(), receipt);
        apply(&mut saved, build);
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        until(&mut saved, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game, saved);
        assert_eq!(game.state.players[0].farm.room_count(), 3);
        assert_eq!(game.state.players[0].farm.material(), to);
        assert!(game.state.players[0].inventory.is_empty());
        let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(restored, game);
        let paid: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|e| {
                e.stage == Stage::PaymentBody
                    && e.operation
                        .as_ref()
                        .is_some_and(|op| op.target == "goods-pay")
                    && e.farm
                        .as_ref()
                        .is_some_and(|f| matches!(f.plan, FarmPlan::Build { .. }))
            })
            .collect();
        assert_eq!(paid.len(), 1);
        assert_eq!(
            paid[0].farm.as_ref().unwrap().cost,
            cards::weekend_room_base(from, to).unwrap()
        );
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state.players[0].farm.room_count(), 2);
        assert_eq!(game.state.players[0].farm.material(), from);
    }
}

#[test]
fn cz_weekend_worker_does_not_offer_a_room_for_another_players_renovation() {
    let mut game = Game::new(7, 0).unwrap();
    own(&mut game, &[CardId::WeekendWorker]);
    game.state.round = game
        .scheduled_space_round("renovate_then_improvement")
        .unwrap();
    game.state
        .spaces
        .push(round_space("renovate_then_improvement"));
    game.state.current_player = Some(1);
    game.state.players[1].inventory = goods(&[(Good::Wood, 1), (Good::Clay, 4), (Good::Reed, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "renovate_then_improvement".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            player: 1,
            plan: FarmPlan::Renovate {
                route: farm::RenovationRoute::NextMaterial,
            },
            room_costs: vec![],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
        },
    );
    for _ in 0..1_500 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        assert!(game.timing_observation().is_none_or(|t| {
            t.choices
                .iter()
                .all(|c| c.source_card != CardId::WeekendWorker)
        }));
        let next = step(&game);
        apply(&mut game, next);
    }
    assert!(game.state.pending.is_none());
    assert_eq!(game.state.players[1].farm.material(), HouseMaterial::Clay);
    assert_eq!(game.state.players[1].farm.room_count(), 2);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Wood);
}

fn normal_step(game: &Game) -> Command {
    if settled(game) && game.state.phase == Phase::Work {
        let owner = &game.state.players[0].inventory;
        let count = |good| owner.get(&good).copied().unwrap_or(0);
        let preferred = if game.state.current_player == Some(0) {
            [
                (count(Good::Clay) < 4, "p5_clay_3"),
                (count(Good::Reed) < 2, "reed_bank"),
                (count(Good::Wood) < 1, "forest"),
                (count(Good::Food) < 6, "day_laborer"),
            ]
            .into_iter()
            .filter_map(|(needed, space)| needed.then_some(space))
            .chain([
                "fishing",
                "day_laborer",
                "p5_wood_4",
                "clay_pit",
                "grain_seeds",
                "p5_reed_stone_wood",
                "plow_field",
                "p5_build_room_or_traveling_players",
            ])
            .collect::<Vec<_>>()
        } else {
            [
                "p5_wood_4",
                "clay_pit",
                "grain_seeds",
                "p5_reed_stone_wood",
                "plow_field",
                "p5_build_room_or_traveling_players",
                "day_laborer",
                "fishing",
                "p5_clay_3",
                "reed_bank",
                "forest",
            ]
            .into_iter()
            .filter(|space| match *space {
                "p5_clay_3" => count(Good::Clay) >= 4,
                "reed_bank" => count(Good::Reed) >= 2,
                "forest" => count(Good::Wood) >= 1,
                _ => true,
            })
            .collect()
        };
        let legal = game.legal_actions();
        if let Some(command) = preferred.into_iter().find_map(|space| legal.iter().find(|command| matches!(command, Command::Place { space: actual, .. } if actual == space))) {
            return command.clone();
        }
    }
    step(game)
}
fn normal_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..5_000 {
        if stop(game) {
            return;
        }
        let command = normal_step(game);
        apply(game, command);
    }
    panic!("normal E+Cz renovation boundary not reached");
}

#[test]
fn cz_weekend_worker_normal_e_cz_hand_play_renovation_room_save_retry_undo_public_record() {
    let decks = vec![Deck::E, Deck::Cz];
    let mut game = (0..1_000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, decks.clone()).unwrap();
            (game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::WeekendWorker)
                && game.scheduled_space_round("renovate_then_improvement") == Some(5))
            .then_some(game)
        })
        .expect("bounded real E+Cz hand with Weekend Worker and the first renovation round");
    let before_play = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::WeekendWorker,
        cost: cards::CostChoice::Resources,
    };
    let receipt = game.apply("normal-weekend-play", command.clone()).unwrap();
    assert_eq!(game.apply("normal-weekend-play", command).unwrap(), receipt);
    finish(&mut game);
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state, before_play);
    normal_until(&mut game, |game| {
        game.state.round == 5 && game.state.current_player == Some(0) && settled(game)
    });
    let before_renovation = game.state.clone();
    let record_before = game.record();
    start_renovation(&mut game, 0, farm::RenovationRoute::NextMaterial);
    accept(&mut game);
    let command = room(&game, cards::RoomCostChoice::Ordinary);
    assert!(game.legal_actions().contains(&command));
    let receipt = game.apply("normal-weekend-room", command.clone()).unwrap();
    assert_eq!(game.apply("normal-weekend-room", command).unwrap(), receipt);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(saved, game);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        assert!(
            replay.observe(viewer).unwrap() == live,
            "viewer {viewer}: replayed gameplay observation differs"
        );
    }
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before_renovation);
    assert_eq!(game.record(), record_before);
}

fn room_payment(game: &Game) -> &Inventory {
    &game
        .state
        .trace
        .iter()
        .rev()
        .find(|event| {
            event.stage == Stage::PaymentBody
                && event
                    .farm
                    .as_ref()
                    .is_some_and(|fact| matches!(fact.plan, FarmPlan::Build { .. }))
        })
        .unwrap()
        .farm
        .as_ref()
        .unwrap()
        .cost
}
fn modified(
    reed: cards::ReedCostPlan,
    frame: Option<cards::FrameMaterial>,
) -> cards::RoomCostChoice {
    cards::RoomCostChoice::Modified {
        base_card: None,
        substitutions: cards::HouseCostPlan {
            miser: false,
            cat_lover: None,
            spars: None,
            designer: None,
            reed,
            frame,
            construction_discount: None,
            contractor_resource: None,
            expert_builder: Default::default(),
        },
    }
}

#[test]
fn cz_weekend_worker_actual_conservator_wood_to_stone_uses_wood_in_its_printed_room_cost() {
    let mut game = before_renovation(
        HouseMaterial::Wood,
        true,
        &[CardId::Conservator],
        farm::RenovationRoute::DirectToStone,
    );
    start_renovation(&mut game, 0, farm::RenovationRoute::DirectToStone);
    accept(&mut game);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Stone);
    let command = room(&game, cards::RoomCostChoice::Ordinary);
    apply(&mut game, command);
    finish(&mut game);
    assert_eq!(
        room_payment(&game),
        &goods(&[(Good::Wood, 1), (Good::Stone, 2), (Good::Reed, 1)])
    );
    assert_eq!(game.state.players[0].farm.room_count(), 3);
}

#[test]
fn cz_weekend_worker_actual_cost_modifiers_share_the_house_substitution_and_reduction_budget() {
    let cases = [
        (
            vec![CardId::Ladder, CardId::FrameBuilder],
            modified(
                cards::ReedCostPlan::Ordinary,
                Some(cards::FrameMaterial::Clay),
            ),
            goods(&[(Good::Wood, 2)]),
        ),
        (
            vec![CardId::ClayRoof, CardId::Bricklayer, CardId::FrameBuilder],
            modified(cards::ReedCostPlan::Roofs { clay: 1, wood: 0 }, None),
            goods(&[(Good::Wood, 1), (Good::Clay, 1)]),
        ),
        (
            vec![CardId::StrawThatchedRoof, CardId::ClayRoof],
            cards::RoomCostChoice::Ordinary,
            goods(&[(Good::Wood, 1), (Good::Clay, 2)]),
        ),
    ];
    for (extras, choice, expected) in cases {
        let mut game = before_renovation(
            HouseMaterial::Wood,
            true,
            &extras,
            farm::RenovationRoute::NextMaterial,
        );
        start_renovation(&mut game, 0, farm::RenovationRoute::NextMaterial);
        accept(&mut game);
        if extras.contains(&CardId::Bricklayer) {
            let invalid = room(
                &game,
                modified(
                    cards::ReedCostPlan::Roofs { clay: 1, wood: 0 },
                    Some(cards::FrameMaterial::Clay),
                ),
            );
            assert!(!game.legal_actions().contains(&invalid));
            reject(&mut game, invalid);
        }
        if extras.contains(&CardId::StrawThatchedRoof) {
            let invalid = room(
                &game,
                modified(cards::ReedCostPlan::Roofs { clay: 1, wood: 0 }, None),
            );
            assert!(!game.legal_actions().contains(&invalid));
            reject(&mut game, invalid);
        }
        let command = room(&game, choice);
        assert!(game.legal_actions().contains(&command));
        apply(&mut game, command);
        finish(&mut game);
        assert_eq!(room_payment(&game), &expected);
        assert_eq!(game.state.players[0].farm.room_count(), 3);
    }
}

#[test]
fn cz_weekend_worker_room_base_cannot_be_replaced_by_carpenter_or_gain_a_stable() {
    let mut game = before_renovation(
        HouseMaterial::Wood,
        true,
        &[CardId::Carpenter],
        farm::RenovationRoute::NextMaterial,
    );
    start_renovation(&mut game, 0, farm::RenovationRoute::NextMaterial);
    accept(&mut game);
    let invalid = room(
        &game,
        cards::RoomCostChoice::Card {
            card: CardId::Carpenter,
        },
    );
    assert!(!game.legal_actions().contains(&invalid));
    reject(&mut game, invalid);
    let mut invalid = room(&game, cards::RoomCostChoice::Ordinary);
    let Command::ChooseFarm {
        plan: FarmPlan::Build { stables, .. },
        ..
    } = &mut invalid
    else {
        unreachable!()
    };
    stables.push(
        *game.state.players[0]
            .farm
            .legal_stable_cells()
            .last()
            .unwrap(),
    );
    reject(&mut game, invalid);
    let command = room(&game, cards::RoomCostChoice::Ordinary);
    apply(&mut game, command);
    finish(&mut game);
    assert_eq!(
        room_payment(&game),
        &goods(&[(Good::Wood, 1), (Good::Clay, 2), (Good::Reed, 1)])
    );
    assert!(game.state.players[0].farm.stables().is_empty());
}

#[test]
fn cz_weekend_worker_wood_payment_does_not_make_a_clay_or_stone_room_wooden() {
    for (from, extras, choice) in [
        (
            HouseMaterial::Wood,
            vec![CardId::WoodCarver],
            cards::RoomCostChoice::Ordinary,
        ),
        (
            HouseMaterial::Clay,
            vec![CardId::WoodCarver, CardId::FrameBuilder],
            modified(
                cards::ReedCostPlan::Ordinary,
                Some(cards::FrameMaterial::Stone),
            ),
        ),
    ] {
        let mut game = before_renovation(from, true, &extras, farm::RenovationRoute::NextMaterial);
        start_renovation(&mut game, 0, farm::RenovationRoute::NextMaterial);
        accept(&mut game);
        assert!(game.legal_actions().iter().all(|command| !matches!(
            command,
            Command::ChooseFarm {
                wood_carver: Some(_),
                ..
            }
        )));
        let mut invalid = room(&game, choice);
        let Command::ChooseFarm {
            plan: FarmPlan::Build { rooms, .. },
            wood_carver,
            ..
        } = &mut invalid
        else {
            unreachable!()
        };
        *wood_carver = Some(crate::wood_carver::FarmDiscount::Room { cell: rooms[0] });
        reject(&mut game, invalid);
        let command = room(&game, choice);
        apply(&mut game, command);
        finish(&mut game);
        assert_eq!(room_payment(&game).get(&Good::Wood), Some(&1));
        assert!(game.wood_carver_available(0).is_some());
    }
}

#[test]
fn cz_weekend_worker_source_expiry_rejects_offer_selection_payment_and_farm_body_atomically() {
    let mut offered = renovation_fixture(HouseMaterial::Wood, true);
    let key = offer(&mut offered);
    let mut inactive = offered.clone();
    deactivate_worker(&mut inactive);
    reject(&mut inactive, Command::ChooseEffect { player: 0, key });
    apply(&mut offered, Command::ChooseEffect { player: 0, key });
    until(&mut offered, |game| {
        game.state.lifecycle.is_empty()
            && game.state.pending.as_ref().is_some_and(|pending| {
                pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
            })
    });
    let command = room(&offered, cards::RoomCostChoice::Ordinary);
    let mut inactive = offered.clone();
    deactivate_worker(&mut inactive);
    reject(&mut inactive, command.clone());
    for stage in [Stage::PaymentBody, Stage::FarmBody] {
        let mut queued = offered.clone();
        apply(&mut queued, command.clone());
        until(&mut queued, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == stage)
        });
        deactivate_worker(&mut queued);
        reject(&mut queued, Command::Advance);
        assert_eq!(queued.state.players[0].farm.room_count(), 2);
    }
}

#[test]
fn cz_weekend_worker_frozen_materials_and_actual_renovation_source_cannot_be_forged() {
    let mut game = before_renovation(
        HouseMaterial::Wood,
        true,
        &[CardId::Conservator],
        farm::RenovationRoute::DirectToStone,
    );
    start_renovation(&mut game, 0, farm::RenovationRoute::DirectToStone);
    accept(&mut game);
    let command = room(&game, cards::RoomCostChoice::Ordinary);
    for fault in 0..3 {
        let mut stale = game.clone();
        let pending = stale.state.pending.as_mut().unwrap();
        match fault {
            0 => {
                let Some(cards::GrantedAction::BuildRoomAfterRenovation { from, .. }) =
                    &mut pending.granted_action
                else {
                    unreachable!()
                };
                *from = HouseMaterial::Clay;
            }
            1 => {
                let PendingCompletion::TimingEffect { frame_id, .. } = &mut pending.completion
                else {
                    unreachable!()
                };
                *frame_id += 10_000;
            }
            2 => {
                let PendingCompletion::TimingEffect {
                    key: BoundaryKey::Ability { instance_id, .. },
                    ..
                } = &mut pending.completion
                else {
                    unreachable!()
                };
                *instance_id += 10_000;
            }
            _ => unreachable!(),
        }
        reject(&mut stale, command.clone());
    }
    let mut changed = renovation_fixture(HouseMaterial::Wood, true);
    accept(&mut changed);
    let command = room(&changed, cards::RoomCostChoice::Ordinary);
    changed.state.players[0].farm = changed.state.players[0]
        .farm
        .plan(FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0;
    reject(&mut changed, command);
}

#[test]
fn cz_weekend_worker_failed_renovation_has_no_room_and_declining_allows_a_later_real_renovation() {
    let mut failed = before_renovation(
        HouseMaterial::Wood,
        true,
        &[],
        farm::RenovationRoute::NextMaterial,
    );
    apply(
        &mut failed,
        Command::Place {
            player: 0,
            worker: 0,
            space: "renovate_then_improvement".into(),
        },
    );
    until(&mut failed, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    failed.state.players[0].inventory.remove(&Good::Clay);
    reject(
        &mut failed,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            player: 0,
            plan: FarmPlan::Renovate {
                route: farm::RenovationRoute::NextMaterial,
            },
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
            decline_hedge_keeper: false,
        },
    );
    assert_eq!(failed.state.players[0].farm.material(), HouseMaterial::Wood);
    assert!(failed.timing_observation().is_none());

    let mut game = before_renovation(
        HouseMaterial::Wood,
        true,
        &[],
        farm::RenovationRoute::NextMaterial,
    );
    game.state.players[0].inventory = goods(&[
        (Good::Food, 20),
        (Good::Wood, 1),
        (Good::Clay, 4),
        (Good::Stone, 4),
        (Good::Reed, 3),
    ]);
    let first_round = game.state.round;
    start_renovation(&mut game, 0, farm::RenovationRoute::NextMaterial);
    offer(&mut game);
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    assert_eq!(game.state.players[0].farm.room_count(), 2);
    until(&mut game, |game| {
        game.state.round == first_round + 1 && game.state.current_player == Some(0) && settled(game)
    });
    start_renovation(&mut game, 0, farm::RenovationRoute::NextMaterial);
    accept(&mut game);
    let command = room(&game, cards::RoomCostChoice::Ordinary);
    apply(&mut game, command);
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Stone);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
}

#[test]
fn cz_weekend_worker_preserves_social_climber_and_the_suspended_improvement_opportunity() {
    let mut game = before_renovation(
        HouseMaterial::Wood,
        true,
        &[CardId::SocialClimber],
        farm::RenovationRoute::NextMaterial,
    );
    start_renovation(&mut game, 0, farm::RenovationRoute::NextMaterial);
    accept(&mut game);
    let command = room(&game, cards::RoomCostChoice::Ordinary);
    apply(&mut game, command);
    let well = Command::ChooseCard {
        player: 0,
        card: CardId::Well,
        cost: cards::CostChoice::Resources,
    };
    until(&mut game, |game| game.legal_actions().contains(&well));
    apply(&mut game, well);
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Well)
    );
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| match &event.result {
            Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                if event.boundary.is_none() && source.card() == CardId::SocialClimber =>
            {
                Some(goods)
            }
            _ => None,
        })
        .collect();
    assert_eq!(receipts, vec![&goods(&[(Good::Stone, 3)])]);
}
