use super::*;

fn inventor() -> CardId {
    CardId::try_from(108034).unwrap()
}

#[test]
fn g_inventor_registers_the_printed_occupation() {
    let card = cards::card(inventor()).expect("Inventor executes");
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
}

fn reduced(goods: Inventory, base: CostChoice) -> CostChoice {
    CostChoice::ResourceReduction {
        goods,
        base: Box::new(base),
    }
}
fn plan(
    card: CardId,
    owned: &[CardId],
    choice: CostChoice,
) -> Result<cards::PlayQuote, cards::CardError> {
    cards::plan_play(
        card,
        &cards::PlayPlanContext {
            owned_cards: owned,
            occupations: 4,
            other_player_occupations: &[],
            farm: cards::FarmFacts {
                family_members: 2,
                unused_cells: 13,
                unbuilt_fences: 15,
                ..cards::FarmFacts::default()
            },
            occupation_food_cost: Some(0),
            round: 2,
        },
        choice,
    )
}
#[test]
fn g_inventor_reads_printed_threshold_and_stacks_with_fixed_and_selected_reductions() {
    assert_eq!(
        cards::play_cost_choices(
            CardId::Fireplace3,
            &[inventor()],
            cards::FarmFacts::default()
        )
        .unwrap(),
        vec![CostChoice::Resources]
    );
    assert_eq!(
        plan(CardId::Fireplace3, &[inventor()], CostChoice::Resources)
            .unwrap()
            .pay,
        goods(&[(Good::Clay, 3)])
    );
    let choice = reduced(goods(&[(Good::Clay, 1)]), CostChoice::Resources);
    assert_eq!(
        plan(CardId::ClayOven, &[inventor(), CardId::Stonecutter], choice)
            .unwrap()
            .pay,
        goods(&[(Good::Clay, 2)])
    );
    let choice = reduced(goods(&[(Good::Clay, 2)]), CostChoice::Resources);
    assert_eq!(
        plan(CardId::ClayOven, &[inventor(), CardId::BakingTray], choice)
            .unwrap()
            .pay,
        goods(&[(Good::Clay, 1), (Good::Stone, 1)])
    );
    assert!(plan(CardId::ClayOven, &[inventor()], CostChoice::Resources).is_err());
    assert!(
        plan(
            CardId::ClayOven,
            &[inventor()],
            reduced(goods(&[(Good::Food, 1)]), CostChoice::Resources)
        )
        .is_err()
    );
    assert!(
        plan(
            CardId::ClayOven,
            &[inventor()],
            reduced(goods(&[(Good::Wood, 1)]), CostChoice::Resources)
        )
        .is_err()
    );
}
#[test]
fn g_inventor_preserves_both_printed_alternatives_and_return_only_upgrade() {
    let owner = [inventor(), CardId::Fireplace2];
    let choices =
        cards::play_cost_choices(CardId::HolidayHouse, &owner, cards::FarmFacts::default())
            .unwrap();
    assert_eq!(choices.len(), 4);
    for good in [Good::Wood, Good::Clay] {
        let base = CostChoice::ResourceAlternative {
            goods: goods(&[(good, 3), (Good::Reed, 2)]),
        };
        let choice = reduced(goods(&[(Good::Reed, 1)]), base);
        assert!(choices.contains(&choice));
        assert_eq!(
            plan(CardId::HolidayHouse, &owner, choice).unwrap().pay,
            goods(&[(good, 3), (Good::Reed, 1)])
        );
    }
    let choices =
        cards::play_cost_choices(CardId::CookingHearth4, &owner, cards::FarmFacts::default())
            .unwrap();
    assert!(choices.contains(&CostChoice::ReturnImprovement {
        card: CardId::Fireplace2
    }));
    let quote = plan(
        CardId::CookingHearth4,
        &owner,
        CostChoice::ReturnImprovement {
            card: CardId::Fireplace2,
        },
    )
    .unwrap();
    assert!(quote.pay.is_empty());
    assert_eq!(quote.return_cards, vec![CardId::Fireplace2]);
    assert!(
        plan(
            CardId::CookingHearth4,
            &owner,
            reduced(
                goods(&[(Good::Clay, 1)]),
                CostChoice::ReturnImprovement {
                    card: CardId::Fireplace2
                }
            )
        )
        .is_err()
    );
    assert!(
        plan(
            CardId::CookingHearth4,
            &owner,
            reduced(
                goods(&[(Good::Clay, 1)]),
                reduced(goods(&[(Good::Clay, 1)]), CostChoice::Resources)
            )
        )
        .is_err()
    );
}
#[test]
fn g_inventor_selected_cost_serialization_requires_the_actual_original_branch() {
    let choice = reduced(
        goods(&[(Good::Clay, 1)]),
        CostChoice::ResourceAlternative {
            goods: goods(&[(Good::Clay, 3), (Good::Reed, 2)]),
        },
    );
    let value = serde_json::to_value(&choice).unwrap();
    assert_eq!(serde_json::from_value::<CostChoice>(value).unwrap(), choice);
    assert!(
        serde_json::from_value::<CostChoice>(
            serde_json::json!({"kind":"resource_reduction","goods":{"clay":1}})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<CostChoice>(
            serde_json::json!({"kind":"resource_reduction","goods":{"clay":1},"base":null})
        )
        .is_err()
    );
}
fn table_fixture() -> CardTable {
    let mut table = CardTable::new([vec![inventor()], vec![], vec![], vec![], vec![]]).unwrap();
    let prepared = table
        .prepare_play(
            0,
            inventor(),
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    table.commit_play(prepared, 1).unwrap();
    table
}
#[test]
fn g_inventor_physical_discount_quote_preserves_source_and_rejects_deactivation() {
    let mut table = table_fixture();
    let prepared = table
        .prepare_play(
            0,
            CardId::CookingHearth4,
            &goods(&[(Good::Clay, 3)]),
            reduced(goods(&[(Good::Clay, 1)]), CostChoice::Resources),
            None,
            2,
        )
        .unwrap();
    let value = serde_json::to_value(&prepared).unwrap();
    assert_eq!(value["resource_reduction_sources"][0]["kind"], "physical");
    let prepared: card_table::PreparedPlay = serde_json::from_value(value).unwrap();
    table.deactivate_occupation(0, inventor(), 1, 10).unwrap();
    assert!(
        table
            .validate_resource_reduction_sources(&prepared, cards::FarmFacts::default())
            .is_err()
    );
    assert!(table.commit_play(prepared, 11).is_err());
    assert!(!table.owned(0).unwrap().contains(&CardId::CookingHearth4));
}
#[test]
fn g_inventor_borrowed_cost_quote_rejects_reacquired_lease_with_same_card() {
    use occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease};
    let mut table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![inventor()],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card, event) in [(0, CardId::JackOfAllTrades, 1), (2, inventor(), 2)] {
        let prepared = table
            .prepare_play(
                owner,
                card,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        table.commit_play(prepared, event).unwrap();
    }
    let source = BorrowedRuleSource {
        jack: table
            .physical_rule_source(0, CardId::JackOfAllTrades)
            .unwrap(),
        copied: table.physical_rule_source(2, inventor()).unwrap(),
        event_id: 3,
    };
    let expiry = LeaseExpiry::NextWorkTurn {
        work_phase_event_id: 20,
        actor: 0,
    };
    table
        .install_occupation_lease(OccupationLease { source, expiry })
        .unwrap();
    let prepared = table
        .prepare_play(
            0,
            CardId::CookingHearth4,
            &goods(&[(Good::Clay, 3)]),
            reduced(goods(&[(Good::Clay, 1)]), CostChoice::Resources),
            None,
            2,
        )
        .unwrap();
    let value = serde_json::to_value(&prepared).unwrap();
    assert_eq!(value["resource_reduction_sources"][0]["kind"], "borrowed");
    table
        .install_occupation_lease(OccupationLease {
            source: BorrowedRuleSource {
                event_id: 4,
                ..source
            },
            expiry,
        })
        .unwrap();
    assert!(
        table
            .validate_resource_reduction_sources(&prepared, cards::FarmFacts::default())
            .is_err()
    );
    assert!(table.commit_play(prepared, 21).is_err());
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-inventor-{}", game.ledger.len()), command)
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
            game.legal_actions().into_iter().find(|c|matches!(c,Command::Place{space,..} if !["major_or_minor","p5_clay_3","starting_player","occupation"].contains(&space.as_str())))
                .unwrap_or_else(||game.recommend().unwrap_or(Command::Advance))
        };
        apply(game, command);
    }
    panic!("short Inventor continuation");
}
#[test]
fn g_inventor_payment_body_rejects_lost_source_without_spending_stock() {
    let seed = (0..50)
        .find(|&seed| Game::new(seed, 0).unwrap().round_order[0] == "major_or_minor")
        .unwrap();
    let mut game = Game::new(seed, 0).unwrap();
    game.state.card_table = table_fixture();
    game.state.players[0].inventory = goods(&[(Good::Clay, 3)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "major_or_minor".into(),
        },
    );
    let choice = Command::ChooseCard {
        player: 0,
        card: CardId::CookingHearth4,
        cost: reduced(goods(&[(Good::Clay, 1)]), CostChoice::Resources),
    };
    until(&mut game, |g| g.legal_actions().contains(&choice));
    apply(&mut game, choice);
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::CardPaymentBody)
            && g.state.lifecycle.is_empty()
    });
    game.state
        .card_table
        .deactivate_occupation(0, inventor(), 1, 999)
        .unwrap();
    let before = game.clone();
    assert!(
        game.apply("inactive-inventor-payment", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Clay, 3)]));
}
#[test]
fn g_inventor_normal_deal_actual_discount_payment_save_retry_undo_public_record() {
    let seed = (0..2000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&inventor())
                && Game::new(seed, 0)
                    .unwrap()
                    .round_order
                    .iter()
                    .take(2)
                    .any(|s| s == "major_or_minor")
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
            .any(|c| matches!(c,Command::ChooseCard{card,..} if *card==inventor()))
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: inventor(),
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
            space: "p5_clay_3".into(),
        },
    );
    until(&mut game, |g| {
        settled(g) && g.state.round == 2 && g.state.current_player == Some(0)
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&3));
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "major_or_minor".into(),
        },
    );
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::CookingHearth4,
        cost: reduced(goods(&[(Good::Clay, 1)]), CostChoice::Resources),
    };
    until(&mut game, |g| g.legal_actions().contains(&command));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let reply = game
        .apply("normal-inventor-hearth", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-inventor-hearth", command.clone())
            .unwrap(),
        reply
    );
    assert_eq!(game, once);
    assert_eq!(
        restored.apply("normal-inventor-hearth", command).unwrap(),
        reply
    );
    until(&mut game, settled);
    until(&mut restored, settled);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), None);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::CookingHearth4)
    );
    assert!(
        !game
            .state
            .card_table
            .major_supply()
            .contains(&CardId::CookingHearth4)
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_inventor_boundary_rejects_erased_discount_provenance() {
    let mut table = table_fixture();
    let prepared = table
        .prepare_play(
            0,
            CardId::CookingHearth4,
            &goods(&[(Good::Clay, 3)]),
            reduced(goods(&[(Good::Clay, 1)]), CostChoice::Resources),
            None,
            2,
        )
        .unwrap();
    let mut value = serde_json::to_value(prepared).unwrap();
    value["resource_reduction_sources"] = serde_json::json!([]);
    let erased: card_table::PreparedPlay = serde_json::from_value(value).unwrap();
    assert!(
        table
            .validate_resource_reduction_sources(&erased, cards::FarmFacts::default())
            .is_err()
    );
    assert!(table.commit_play(erased, 20).is_err());
}
