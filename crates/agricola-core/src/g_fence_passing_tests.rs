use super::*;
#[test]
fn g_fence_passing_cards_printed_contracts() {
    for numeric in [108079, 108090] {
        let definition =
            cards::card(CardId::try_from(numeric).unwrap()).expect("passing fence card executes");
        assert_eq!(
            definition.cost,
            cards::CardCost::Resources {
                goods: Inventory::new()
            }
        );
        assert_eq!(definition.printed_points, 0);
        assert_eq!(
            serde_json::to_value(definition.play_disposition).unwrap(),
            "pass_left"
        );
        assert!(
            !cards::on_play(CardId::try_from(numeric).unwrap(), 2)
                .unwrap()
                .is_empty()
        );
    }
}
use farm::{CellId, EdgeId, Farm, FarmPlan};
use farm_actions::FarmCostContext;
fn cell(id: u8) -> CellId {
    CellId::try_from(id).unwrap()
}
fn perimeter(cells: &[CellId]) -> Vec<EdgeId> {
    let mut counts = std::collections::BTreeMap::new();
    for cell in cells {
        for edge in cell.edges() {
            *counts.entry(edge).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .filter_map(|(edge, count)| (count == 1).then_some(edge))
        .collect()
}
fn fenced(cells: &[CellId]) -> Farm {
    Farm::new()
        .plan(FarmPlan::Fence {
            edges: perimeter(cells),
        })
        .unwrap()
        .0
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-fence-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..220 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let next = actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["clay_pit", "p5_clay_3", "fishing", "traveling_players", "day_laborer", "reed_bank", "plow_field", "p5_reed_stone_wood", "p5_animals"].contains(&space.as_str()))).cloned())
            .or_else(|| game.recommend()).expect("fence effect continues");
        apply(game, next);
    }
    panic!("fence boundary did not appear");
}
fn begin_card(game: &mut Game, card: CardId) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseCard { card: candidate, .. } if *candidate == card))
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
    drive(game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
        })
    });
}
#[test]
fn beta_village_school_waives_one_hammer_transfer_without_creating_wood() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Hammer,
            CardId::VillageSchool,
            CardId::Woodcutter,
            CardId::Spices,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in [CardId::Woodcutter, CardId::VillageSchool] {
        let plan = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Stone, 1), (Good::Reed, 1)]),
                CostChoice::Resources,
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state.card_table.commit_play(plan, activation).unwrap();
    }
    game.state.players[1].farm = fenced(&[cell(6)]);
    game.state.players[0].inventory.clear();
    assert!(
        !game
            .card_choices_for_card_at(0, "starting_player", CardId::Hammer)
            .is_empty()
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Hammer,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Hammer,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |g| g.timing_observation().is_some());
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.choices[0].source_card, CardId::VillageSchool);
    assert_eq!(timing.choices[0].execution, abilities::Execution::Mandatory);
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: timing.choices[0].key,
            option: EffectOption::VillageSchoolDiscount {
                position: 0,
                resource: Good::Wood,
            },
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(!game.state.players[1].inventory.contains_key(&Good::Wood));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Hammer)
    );
}

#[test]
fn g_hammer_pays_only_snapshotted_fenced_opponents_then_real_fences() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![CardId::Hammer], vec![], vec![], vec![], vec![]]).unwrap();
    for player in [0, 1, 3] {
        game.state.players[player].farm = fenced(&[cell(6)]);
    }
    game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::Hammer)
            .is_empty()
    );
    game.state.players[0].inventory = goods(&[(Good::Wood, 5)]);
    begin_card(&mut game, CardId::Hammer);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
    for player in [1, 3] {
        assert_eq!(
            game.state.players[player].inventory.get(&Good::Wood),
            Some(&1)
        );
    }
    assert!(!game.state.players[2].inventory.contains_key(&Good::Wood));
    let edges: Vec<_> = cell(7)
        .edges()
        .into_iter()
        .filter(|edge| !game.state.players[0].farm.fences().contains(edge))
        .collect();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            player: 0,
            plan: FarmPlan::Fence { edges },
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.fences().len(), 7);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Hammer)
    );
    let paid: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| event.boundary.is_none())
        .filter_map(|event| match (&event.subject, &event.result) {
            (
                Some(LifecycleSubject::ImmediateCardPlayerPayment {
                    source,
                    recipient,
                    goods: paid,
                }),
                Some(LifecycleResult::Payment { goods: actual }),
            ) => {
                assert_eq!(source.card, CardId::Hammer);
                assert_eq!(source.owner, 0);
                assert_eq!(paid, actual);
                Some(*recipient)
            }
            _ => None,
        })
        .collect();
    assert_eq!(paid, vec![1, 3]);
    for recipient in [1, 3] {
        assert!(game.state.lifecycle_trace.iter().any(|event| event.actor == Some(recipient) && matches!(&event.result, Some(LifecycleResult::ImmediateCardReceipt { from: GoodsSource::PlayerStock { player: 0 }, goods: received, .. }) if received == &goods(&[(Good::Wood, 1)]))));
    }
}
fn paddocks_fixture(extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut cards = vec![CardId::Paddocks, CardId::Academic];
    cards.extend_from_slice(extra);
    game.state.card_table = CardTable::new([cards, vec![], vec![], vec![], vec![]]).unwrap();
    for card in std::iter::once(CardId::Academic).chain(extra.iter().copied()) {
        let play = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Food, 100)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(play, event).unwrap();
    }
    game.state.players[0].farm = fenced(&[cell(6), cell(7), cell(8), cell(11), cell(12), cell(13)]);
    game.state.players[0].inventory.clear();
    game
}
#[test]
fn g_paddocks_requires_occupation_and_pasture_and_rejects_outside_edges() {
    let id = CardId::Paddocks;
    assert_eq!(
        cards::card(id).unwrap().prerequisite,
        cards::Prerequisite::OccupationsAndPastures {
            occupations: 1,
            pastures: 1
        }
    );
    for (occupations, pastures) in [(0, 1), (1, 0)] {
        let context = cards::PlayPlanContext {
            owned_cards: &[],
            occupations,
            farm: cards::FarmFacts {
                pastures,
                ..Default::default()
            },
            other_player_occupations: &[],
            occupation_food_cost: None,
            round: 1,
        };
        assert!(cards::plan_play(id, &context, CostChoice::Resources).is_err());
    }
    let game = paddocks_fixture(&[]);
    let grant = cards::GrantedAction::SplitPastures { maximum_fences: 4 };
    let outside = FarmPlan::Fence {
        edges: cell(9).edges().into_iter().collect(),
    };
    assert!(
        game.quote_farm_cost(
            0,
            &game.state.players[0].farm,
            &outside,
            &[],
            None,
            FarmCostContext {
                wood_substitution: None,
                grant: Some(&grant),
                work_turn: None,
                decline_hedge_keeper: false,
            }
        )
        .is_err()
    );

    let shared_edge = |first: u8, second: u8| {
        cell(first)
            .edges()
            .into_iter()
            .find(|edge| cell(second).edges().contains(edge))
            .unwrap()
    };
    let mut game = paddocks_fixture(&[]);
    let outer = fenced(&[cell(6), cell(7), cell(11), cell(12)]);
    game.state.players[0].farm = outer
        .plan(FarmPlan::Fence {
            edges: vec![shared_edge(6, 7), shared_edge(11, 12)],
        })
        .unwrap()
        .0;
    assert_eq!(game.state.players[0].farm.pastures().len(), 2);
    let edges = vec![shared_edge(6, 11), shared_edge(7, 12)];
    let split_both = FarmPlan::Fence { edges };
    assert!(game.state.players[0].farm.plan(split_both.clone()).is_ok());
    begin_card(&mut game, CardId::Paddocks);
    let command = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: split_both,
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    assert!(!game.legal_actions().contains(&command));
    let before = game.clone();
    assert!(game.apply("split-two-pastures", command).is_err());
    assert_eq!(game, before);
}
#[test]
fn g_paddocks_free_split_is_actual_fence_build_and_uses_hedge_keeper() {
    let mut game = paddocks_fixture(&[CardId::Farmer, CardId::HedgeKeeper]);
    begin_card(&mut game, CardId::Paddocks);
    let edges = vec![
        EdgeId::try_from(11).unwrap(),
        EdgeId::try_from(28).unwrap(),
        EdgeId::try_from(29).unwrap(),
        EdgeId::try_from(34).unwrap(),
        EdgeId::try_from(35).unwrap(),
    ];
    let command = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: FarmPlan::Fence { edges },
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.fences().len(), 15);
    assert!(game.state.trace.iter().any(|entry| {
        entry.stage == Stage::FarmBody
            && entry
                .operation
                .as_ref()
                .is_some_and(|operation| operation.target == "fence-build")
            && entry.farm.as_ref().is_some_and(|fact| {
                fact.cost.is_empty()
                    && fact
                        .result
                        .as_ref()
                        .is_some_and(|result| result.pasture_change.is_some())
            })
    }));
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    let keeper = game
        .state
        .card_table
        .rule_source(0, CardId::HedgeKeeper)
        .unwrap();
    assert_eq!(game.source_uses(keeper.use_key()), 1);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Paddocks)
    );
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
fn choose_card(game: &mut Game, card: CardId) {
    drive(game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseCard { card: candidate, .. } if *candidate == card))
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
}
fn fence_command(player: usize, edges: Vec<EdgeId>) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        player,
        plan: FarmPlan::Fence { edges },
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    }
}
fn fence_boundary(game: &mut Game, player: usize) {
    drive(game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == player && pending.stage == Stage::ActionChoice)
    });
}
fn verify_saved_fences(game: &mut Game, command: Command, id: &str) {
    assert!(game.legal_actions().contains(&command));
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&*game).unwrap()).unwrap();
    let accepted = game.apply(id, command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply(id, command.clone()).unwrap(), accepted);
    assert_eq!(*game, once);
    assert_eq!(saved.apply(id, command).unwrap(), accepted);
    assert_eq!(*game, saved);
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    drive(&mut saved, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(*game, saved);
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}
#[test]
fn g_hammer_normal_hand_real_peer_payment_save_retry_undo_and_public_record() {
    let mut game = Game::with_decks(101, 0, vec![Deck::E, Deck::G]).unwrap();
    assert_eq!(game.round_order[0], "fences");
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Hammer)
    );
    place(&mut game, 0, 0, "forest");
    drive(&mut game, |game| ready(game, 1));
    place(&mut game, 1, 0, "p5_wood_4");
    drive(&mut game, |game| ready(game, 0));
    place(&mut game, 0, 1, "grain_seeds");
    drive(&mut game, |game| ready(game, 1));
    place(&mut game, 1, 1, "fences");
    fence_boundary(&mut game, 1);
    apply(&mut game, fence_command(1, perimeter(&[cell(6)])));
    drive(&mut game, |game| game.state.round == 2 && ready(game, 0));
    place(&mut game, 0, 0, "forest");
    drive(&mut game, |game| ready(game, 0));
    let before = game.state.clone();
    place(&mut game, 0, 1, "starting_player");
    choose_card(&mut game, CardId::Hammer);
    fence_boundary(&mut game, 0);
    verify_saved_fences(
        &mut game,
        fence_command(0, perimeter(&[cell(6)])),
        "hammer-paid-fences",
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[0].farm.fences().len(), 4);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Hammer)
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| event.actor == Some(1) && matches!(&event.result, Some(LifecycleResult::ImmediateCardReceipt { from: GoodsSource::PlayerStock { player: 0 }, goods: received, .. }) if received == &goods(&[(Good::Wood, 1)]))));
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_paddocks_normal_hand_real_free_split_save_retry_undo_and_public_record() {
    let mut game = Game::with_decks(918, 0, vec![Deck::E, Deck::G]).unwrap();
    assert_eq!(game.round_order[0], "fences");
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Paddocks)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Academic)
    );
    place(&mut game, 0, 0, "occupation");
    choose_card(&mut game, CardId::Academic);
    drive(&mut game, |game| ready(game, 0));
    place(&mut game, 0, 1, "forest");
    drive(&mut game, |game| game.state.round == 2 && ready(game, 0));
    place(&mut game, 0, 0, "forest");
    drive(&mut game, |game| ready(game, 0));
    place(&mut game, 0, 1, "fences");
    fence_boundary(&mut game, 0);
    apply(&mut game, fence_command(0, perimeter(&[cell(6), cell(7)])));
    drive(&mut game, |game| game.state.round == 3 && ready(game, 0));
    let before = game.state.clone();
    place(&mut game, 0, 0, "starting_player");
    choose_card(&mut game, CardId::Paddocks);
    fence_boundary(&mut game, 0);
    verify_saved_fences(
        &mut game,
        fence_command(0, vec![EdgeId::try_from(28).unwrap()]),
        "paddocks-free-split",
    );
    assert_eq!(game.state.players[0].farm.fences().len(), 7);
    assert_eq!(game.state.players[0].farm.pastures().len(), 2);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Paddocks)
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
