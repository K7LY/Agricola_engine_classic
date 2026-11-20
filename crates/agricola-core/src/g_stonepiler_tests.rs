use super::*;

fn stonepiler() -> CardId {
    CardId::try_from(108053).unwrap()
}

#[test]
fn g_stonepiler_registers_the_printed_occupation() {
    let card = cards::card(stonepiler()).expect("Stonepiler executes");
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
}

use crate::farm::{CellId, FarmPlan};
use crate::farm_actions::FarmCostContext;
fn cell(x: u8, y: u8) -> CellId {
    CellId::new(x, y).unwrap()
}
fn stable() -> FarmPlan {
    FarmPlan::Build {
        rooms: vec![],
        stables: vec![cell(2, 0)],
    }
}
fn fence() -> FarmPlan {
    FarmPlan::Fence {
        edges: cell(2, 0).edges().into_iter().collect(),
    }
}
fn fixture(extra: &[CardId], stock: Inventory) -> Game {
    let mut game = Game::new(37, 0).unwrap();
    let cards: Vec<_> = std::iter::once(stonepiler())
        .chain(extra.iter().copied())
        .collect();
    game.state.card_table =
        CardTable::new([cards.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for card in cards {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[
                    (Good::Wood, 30),
                    (Good::Stone, 30),
                    (Good::Food, 30),
                    (Good::Clay, 30),
                    (Good::Reed, 30),
                ]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory = stock;
    game
}
fn quote(
    game: &Game,
    plan: &FarmPlan,
    covered: u32,
    discount: Option<wood_carver::FarmDiscount>,
) -> Result<Inventory, RuleError> {
    let room_costs = match plan {
        FarmPlan::Build { rooms, .. } => vec![cards::RoomCostChoice::Ordinary; rooms.len()],
        _ => vec![],
    };
    game.quote_farm_payment(
        0,
        &game.state.players[0].farm,
        plan,
        &room_costs,
        None,
        FarmCostContext::default(),
        discount,
        Some(game.construction_payment(0, covered)?),
    )
}
#[test]
fn g_stonepiler_exact_mixed_and_odd_payments_follow_remaining_wood() {
    let game = fixture(&[], Inventory::new());
    assert_eq!(
        quote(&game, &stable(), 1, None).unwrap(),
        goods(&[(Good::Wood, 1), (Good::Stone, 1)])
    );
    assert_eq!(
        quote(&game, &stable(), 2, None).unwrap(),
        goods(&[(Good::Stone, 1)])
    );
    for (covered, wood, stone) in [(1, 3, 1), (2, 2, 1), (3, 1, 2), (4, 0, 2)] {
        assert_eq!(
            quote(&game, &fence(), covered, None).unwrap(),
            goods(&[(Good::Wood, wood), (Good::Stone, stone)])
        );
    }
    assert!(quote(&game, &stable(), 3, None).is_err());
    assert!(quote(&game, &fence(), 5, None).is_err());
    assert!(game.construction_payment(0, 0).is_err());
    let mut value = serde_json::to_value(game.construction_payment(0, 2).unwrap()).unwrap();
    value["covered_wood"] = serde_json::json!(0);
    assert!(serde_json::from_value::<ConstructionPayment>(value).is_err());
}
#[test]
fn g_stonepiler_ordinary_discounts_precede_substitution_and_rooms_are_excluded() {
    let game = fixture(&[CardId::WoodCarver], Inventory::new());
    assert_eq!(
        quote(
            &game,
            &stable(),
            1,
            Some(wood_carver::FarmDiscount::Stables {})
        )
        .unwrap(),
        goods(&[(Good::Stone, 1)])
    );
    assert!(
        quote(
            &game,
            &stable(),
            2,
            Some(wood_carver::FarmDiscount::Stables {})
        )
        .is_err()
    );
    assert_eq!(
        quote(
            &game,
            &fence(),
            3,
            Some(wood_carver::FarmDiscount::Fences {})
        )
        .unwrap(),
        goods(&[(Good::Stone, 2)])
    );
    let mixed = FarmPlan::Build {
        rooms: vec![cell(0, 1)],
        stables: vec![cell(2, 0)],
    };
    assert_eq!(
        quote(&game, &mixed, 2, None).unwrap(),
        goods(&[(Good::Wood, 5), (Good::Reed, 2), (Good::Stone, 1)])
    );
    assert!(quote(&game, &mixed, 3, None).is_err());
    assert!(
        quote(
            &game,
            &FarmPlan::Build {
                rooms: vec![cell(0, 1)],
                stables: vec![]
            },
            1,
            None
        )
        .is_err()
    );
    let game = fixture(&[CardId::Sawhorse], Inventory::new());
    assert!(quote(&game, &stable(), 1, None).is_err());
    assert_eq!(
        game.quote_farm_payment(
            0,
            &game.state.players[0].farm,
            &stable(),
            &[],
            None,
            FarmCostContext::default(),
            None,
            None
        )
        .unwrap(),
        Inventory::new()
    );
}
#[test]
fn g_stonepiler_legal_candidates_use_actual_stone_capacity_without_funding_rooms() {
    let mut game = fixture(&[], goods(&[(Good::Stone, 1)]));
    let choices = game.farm_choices(0, "build_rooms_or_stables");
    assert!(choices.iter().any(|c| {
        c.plan == stable()
            && c.construction_payment
                .is_some_and(|p| p.covered_wood.get() == 2)
    }));
    assert!(
        choices
            .iter()
            .all(|c| !matches!(&c.plan,FarmPlan::Build{rooms,..} if !rooms.is_empty()))
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Stone, 1)]));
    assert_eq!(
        game.fence_piece_budget(0, &goods(&[(Good::Stone, 2)]), None, None),
        4
    );
    let activation = game
        .state
        .card_table
        .activation(stonepiler())
        .unwrap()
        .event_id;
    let event = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, stonepiler(), activation, event)
        .unwrap();
    assert!(game.farm_choices(0, "build_rooms_or_stables").is_empty());
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-stone-{}", game.ledger.len()), command)
        .unwrap();
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if ready(game) {
            return;
        }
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
            game.legal_actions().into_iter().find(|c|matches!(c,Command::Place{space,..} if !["occupation","p5_reed_stone_wood","build_rooms_or_stables","starting_player"].contains(&space.as_str())))
                .unwrap_or_else(||game.recommend().unwrap_or(Command::Advance))
        };
        apply(game, command);
    }
    panic!("short Stonepiler continuation");
}
fn choice(game: &Game) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        decline_hedge_keeper: false,
        player: 0,
        plan: stable(),
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        construction_payment: Some(game.construction_payment(0, 2).unwrap()),
    }
}
fn select_stable(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    let command = choice(game);
    until(game, |g| g.legal_actions().contains(&command));
    apply(game, command);
}
#[test]
fn g_stonepiler_payment_and_build_bodies_reject_source_loss() {
    for stage in [Stage::PaymentBody, Stage::FarmBody] {
        let mut game = fixture(&[], goods(&[(Good::Stone, 1)]));
        select_stable(&mut game);
        until(&mut game, |g| {
            g.state.pending.as_ref().is_some_and(|p| p.stage == stage)
                && g.state.lifecycle.is_empty()
        });
        let activation = game
            .state
            .card_table
            .activation(stonepiler())
            .unwrap()
            .event_id;
        let event = game.allocate_id().unwrap();
        game.state
            .card_table
            .deactivate_occupation(0, stonepiler(), activation, event)
            .unwrap();
        let before = game.clone();
        assert!(
            game.apply("inactive-stone-build", Command::Advance)
                .is_err()
        );
        assert_eq!(game, before);
        assert!(game.state.players[0].farm.stables().is_empty());
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Stone)
                .copied()
                .unwrap_or(0),
            u32::from(stage == Stage::PaymentBody)
        );
    }
}
fn borrowed() -> (Game, occupation_sources::OccupationLease) {
    use occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease};
    let mut game = Game::new(37, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![stonepiler()],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [(0, CardId::JackOfAllTrades), (2, stonepiler())] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    let event_id = game.allocate_id().unwrap();
    let source = BorrowedRuleSource {
        jack: game
            .state
            .card_table
            .physical_rule_source(0, CardId::JackOfAllTrades)
            .unwrap(),
        copied: game
            .state
            .card_table
            .physical_rule_source(2, stonepiler())
            .unwrap(),
        event_id,
    };
    let lease = OccupationLease {
        source,
        expiry: LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 0,
        },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Stone, 1)]);
    game.state.players[2].inventory = goods(&[(Good::Stone, 5)]);
    (game, lease)
}
#[test]
fn g_stonepiler_borrowed_build_pays_only_borrower_and_old_lease_cannot_be_reused() {
    let (mut game, _) = borrowed();
    assert_eq!(
        serde_json::to_value(game.construction_payment(0, 2).unwrap()).unwrap()["source"]["kind"],
        "borrowed"
    );
    select_stable(&mut game);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), None);
    assert_eq!(game.state.players[2].inventory.get(&Good::Stone), Some(&5));
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    let (mut game, lease) = borrowed();
    select_stable(&mut game);
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::PaymentBody)
            && g.state.lifecycle.is_empty()
    });
    let event_id = game.allocate_id().unwrap();
    game.state
        .card_table
        .install_occupation_lease(occupation_sources::OccupationLease {
            source: occupation_sources::BorrowedRuleSource {
                event_id,
                ..lease.source
            },
            expiry: lease.expiry,
        })
        .unwrap();
    let before = game.clone();
    assert!(game.apply("old-stone-lease", Command::Advance).is_err());
    assert_eq!(game, before);
}
#[test]
fn g_stonepiler_normal_deal_actual_stone_receipt_build_save_retry_undo_public_record() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&stonepiler())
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
    until(&mut game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ChooseCard{card,..} if *card==stonepiler()))
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: stonepiler(),
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        settled(g) && g.state.current_player == Some(0)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_reed_stone_wood".into(),
        },
    );
    until(&mut game, |g| {
        settled(g) && g.state.round == 2 && g.state.current_player == Some(0)
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    let command = choice(&game);
    until(&mut game, |g| g.legal_actions().contains(&command));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let reply = game.apply("normal-stone-stable", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-stone-stable", command.clone()).unwrap(),
        reply
    );
    assert_eq!(game, once);
    assert_eq!(
        restored.apply("normal-stone-stable", command).unwrap(),
        reply
    );
    until(&mut game, settled);
    until(&mut restored, settled);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    game.validate().unwrap();
    let record = game.record();
    let json = serde_json::to_value(&record).unwrap();
    assert!(!json.to_string().contains("activation_event_id"));
    assert_eq!(record.replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn stonepiler_compound_renovation_offers_and_pays_stone_for_fences() {
    let mut game = fixture(
        &[],
        goods(&[(Good::Clay, 2), (Good::Reed, 1), (Good::Stone, 2)]),
    );
    set_current_round_space_for_test(&mut game, "renovate_then_fences");
    assert!(
        game.has_farm_action(0, "renovate_then_fences"),
        "affordable renovation choices: {:?}",
        game.farm_choices(0, "renovate_then_fences")
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "renovate_then_fences".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Renovate { .. },
                    ..
                }
            )
        })
    });
    let renovation = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Renovate {
                        route: farm::RenovationRoute::NextMaterial
                    },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, renovation);
    until(&mut game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::ActionChoice
                && matches!(
                    pending.progress,
                    compound_actions::ActionProgress::RenovateThenFences {
                        renovated: true,
                        ..
                    }
                )
        })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseFarm {
            plan: FarmPlan::Fence { edges },
            construction_payment: Some(payment), ..
        } if edges.len() == 4 && payment.covered_wood.get() == 4)
        })
        .expect("a fence payable with two Stone is offered after renovation");
    apply(&mut game, command);
    until(&mut game, settled);
    assert_eq!(
        game.state.players[0].farm.material(),
        farm::HouseMaterial::Clay
    );
    assert_eq!(game.state.players[0].farm.fences().len(), 4);
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn g_stonepiler_wood_carver_payment_triggers_architect_on_stable() {
    let mut game = fixture(
        &[CardId::WoodCarver, CardId::Architect],
        goods(&[(Good::Stone, 1)]),
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    let command = Command::ChooseFarm {
        wood_substitution: None,
        player: 0,
        plan: stable(),
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: Some(wood_carver::FarmDiscount::Stables {}),
        construction_payment: Some(game.construction_payment(0, 1).unwrap()),
        decline_hedge_keeper: false,
    };
    until(&mut game, |game| game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, settled);

    let payments: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::PaymentBody)
        .map(|event| event.farm.as_ref().unwrap().cost.clone())
        .collect();
    assert_eq!(payments, vec![goods(&[(Good::Stone, 1)])]);
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && matches!(&event.result,
            Some(LifecycleResult::AbilityReceipt { source, goods: received, .. })
                if source.card() == CardId::Architect && *received == goods(&[(Good::Food, 1)]))
            })
            .count(),
        1
    );
}
