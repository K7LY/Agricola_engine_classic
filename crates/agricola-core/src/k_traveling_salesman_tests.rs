//! Original improvement permissions and Traveling Salesman replacements.
use super::*;
use crate::abilities::Execution;
use crate::cards::CardKind;
use crate::farm::HouseMaterial;

fn apply(game: &mut Game, command: Command) {
    let id = format!("timing-{}", game.ledger.len());
    game.apply(&id, command).unwrap();
}

fn fixture(starting_player: usize, hands: [Vec<CardId>; PLAYER_COUNT]) -> Game {
    let mut game = Game::new(9137, starting_player).unwrap();
    // Resolver fixtures provide explicit physical hands independently of
    // shuffled normal-deal integration tests, without enabling hand play.
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Wood, 20),
            (Good::Stone, 20),
            (Good::Clay, 20),
            (Good::Reed, 20),
            (Good::Food, 20),
        ]);
    }
    game
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == CardKind::Occupation).then_some(0);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            game.card_play_conditions(player, fee),
            game.state.round,
        )
        .unwrap();
    let instance = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, instance)
        .unwrap();
}

fn extra_card_play_until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..250 {
        if condition(game) {
            return;
        }
        let mandatory = game.timing_observation().and_then(|timing| {
            timing
                .choices
                .into_iter()
                .find(|choice| choice.execution == Execution::Mandatory)
                .map(|choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                })
        });
        apply(game, mandatory.unwrap_or(Command::Advance));
    }
    panic!("extra card play did not reach its continuation");
}

fn extra_card_play_select(game: &mut Game, card: CardId) {
    extra_card_play_until(game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseCard { card: candidate, .. } if *candidate == card))
    });
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseCard { card: candidate, .. } if *candidate == card)).unwrap();
    apply(game, command);
}

fn extra_card_play_offer(game: &mut Game, source: CardId) -> BoundaryKey {
    extra_card_play_until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == source)
        })
    });
    game.timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == source)
        .unwrap()
        .key
}

#[test]
fn k_traveling_salesman_merchant_four_minors_and_single_food() {
    let mut game = fixture(
        0,
        [
            vec![
                CardId::TravelingSalesman,
                CardId::Merchant,
                CardId::Spices,
                CardId::ClayRoof,
                CardId::FishingRod,
                CardId::BreadPaddle,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut game, 0, CardId::TravelingSalesman);
    activate(&mut game, 0, CardId::Merchant);
    game.state.players[0].inventory = goods(&[(Good::Wood, 4), (Good::Food, 1)]);
    crate::set_current_round_space_for_test(&mut game, "major_or_minor");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "major_or_minor".into(),
        },
    );
    extra_card_play_until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 0,
            })
    });
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        },
    );
    extra_card_play_select(&mut game, CardId::Spices);
    extra_card_play_select(&mut game, CardId::ClayRoof);
    let key = extra_card_play_offer(&mut game, CardId::Merchant);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    extra_card_play_select(&mut game, CardId::FishingRod);
    extra_card_play_select(&mut game, CardId::BreadPaddle);
    extra_card_play_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        game.state
            .card_table
            .played_cards()
            .filter(|id| [
                CardId::Spices,
                CardId::ClayRoof,
                CardId::FishingRod,
                CardId::BreadPaddle
            ]
            .contains(id))
            .count(),
        4
    );
    let activation = game
        .state
        .card_table
        .activation(CardId::TravelingSalesman)
        .unwrap();
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation.event_id
        }),
        1
    );
}
#[test]
fn k_traveling_salesman_merchant_two_majors_keeps_printed_costs() {
    let mut game = fixture(
        0,
        [
            vec![CardId::TravelingSalesman, CardId::Merchant],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut game, 0, CardId::TravelingSalesman);
    activate(&mut game, 0, CardId::Merchant);
    game.state.players[0].inventory = goods(&[(Good::Clay, 5), (Good::Food, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    extra_card_play_until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 0,
            })
    });
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        },
    );
    extra_card_play_select(&mut game, CardId::Fireplace2);
    let key = extra_card_play_offer(&mut game, CardId::Merchant);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    extra_card_play_select(&mut game, CardId::Fireplace3);
    extra_card_play_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    let owned = game.state.card_table.owned(0).unwrap();
    assert!(owned.contains(&CardId::Fireplace2) && owned.contains(&CardId::Fireplace3));
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
}

#[test]
fn k_traveling_salesman_businessman_three_minors_when_later_slot_replaced() {
    let mut game = fixture(
        0,
        [
            vec![
                CardId::TravelingSalesman,
                CardId::Businessman,
                CardId::Spices,
                CardId::ClayRoof,
                CardId::FishingRod,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut game, 0, CardId::TravelingSalesman);
    activate(&mut game, 0, CardId::Businessman);
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Clay, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    extra_card_play_until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 1,
            })
    });
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 1,
        },
    );
    extra_card_play_select(&mut game, CardId::Spices);
    let key = extra_card_play_offer(&mut game, CardId::Businessman);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    extra_card_play_select(&mut game, CardId::ClayRoof);
    extra_card_play_select(&mut game, CardId::FishingRod);
    extra_card_play_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    let owned = game.state.card_table.owned(0).unwrap();
    assert!(owned.contains(&CardId::ClayRoof));
    assert!(owned.contains(&CardId::FishingRod));
    assert!(!owned.contains(&CardId::Fireplace2));
}
#[test]
fn k_traveling_salesman_original_source_loss_and_card_grant_exclusion() {
    let mut game = fixture(
        0,
        [
            vec![CardId::TravelingSalesman, CardId::Spices],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut game, 0, CardId::TravelingSalesman);
    game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    extra_card_play_until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 0,
            })
    });
    let normal = game.clone();
    let mut grant = normal.clone();
    grant.state.pending.as_mut().unwrap().space = "card_grant".into();
    grant.state.pending.as_mut().unwrap().granted_action =
        Some(cards::GrantedAction::PlayImprovement {
            opportunity: cards::ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 },
            required_printed_resource: None,
        });
    let before = grant.clone();
    assert!(
        grant
            .apply(
                "no-card-replacement",
                Command::ChooseImprovementReplacement {
                    player: 0,
                    opportunity_index: 0
                }
            )
            .is_err()
    );
    assert_eq!(grant, before);
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        },
    );
    let before = game.clone();
    assert!(
        game.apply(
            "repeat-plan",
            Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 0
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let selected = Command::ChooseCard {
        player: 0,
        card: CardId::Fireplace2,
        cost: CostChoice::Resources,
    };
    apply(&mut game, selected);
    extra_card_play_until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::CardPaymentBody)
    });
    let mut lost = game.clone();
    lost.state.card_table =
        CardTable::new([vec![CardId::Spices], vec![], vec![], vec![], vec![]]).unwrap();
    let before = lost.clone();
    assert!(lost.apply("lost-travel-source", Command::Advance).is_err());
    assert_eq!(lost, before);
}

#[test]
fn k_traveling_salesman_authority_unresolved_renovation_after_blocks_replacement() {
    let mut game = fixture(
        0,
        [
            vec![
                CardId::TravelingSalesman,
                CardId::SocialClimber,
                CardId::Spices,
                CardId::ClayRoof,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut game, 0, CardId::TravelingSalesman);
    activate(&mut game, 0, CardId::SocialClimber);
    crate::set_current_round_space_for_test(&mut game, "renovate_then_improvement");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "renovate_then_improvement".into(),
        },
    );
    extra_card_play_until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: crate::farm::FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
        },
    );
    extra_card_play_until(&mut game, |g| {
        !g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    let replacement = Command::ChooseImprovementReplacement {
        player: 0,
        opportunity_index: 0,
    };
    let mut settled = game.clone();
    extra_card_play_until(&mut settled, |g| g.state.lifecycle.is_empty());
    assert!(
        settled.legal_actions().contains(&replacement),
        "the completed renovation has a valid replacement after its reactions settle"
    );
    let before = game.clone();
    assert_eq!(
        game.apply(
            "unresolved-renovation-replacement",
            Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 0
            }
        ),
        Err(RuleError::ResolutionPending)
    );
    assert_eq!(game, before);
}

fn return_owned_to_hand(game: &mut Game, player: usize, card: CardId) {
    let mut wire = serde_json::to_value(&game.state.card_table).unwrap();
    let card_value = serde_json::to_value(card).unwrap();
    wire["owned"][player]
        .as_array_mut()
        .unwrap()
        .retain(|id| id != &card_value);
    wire["hands"][player]
        .as_array_mut()
        .unwrap()
        .push(card_value.clone());
    wire["activations"]
        .as_array_mut()
        .unwrap()
        .retain(|played| played["card"] != card_value);
    game.state.card_table = serde_json::from_value(wire).unwrap();
}

#[test]
fn k_traveling_salesman_authority_businessman_loss_at_prepare_payment_and_body() {
    let mut selected = fixture(
        0,
        [
            vec![
                CardId::TravelingSalesman,
                CardId::Businessman,
                CardId::Spices,
                CardId::ClayRoof,
                CardId::FishingRod,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut selected, 0, CardId::TravelingSalesman);
    activate(&mut selected, 0, CardId::Businessman);
    apply(
        &mut selected,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    extra_card_play_until(&mut selected, |g| {
        g.legal_actions()
            .contains(&Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 1,
            })
    });
    apply(
        &mut selected,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 1,
        },
    );
    let choose = Command::ChooseCard {
        player: 0,
        card: CardId::FishingRod,
        cost: CostChoice::Resources,
    };
    for checkpoint in [Stage::ActionChoice, Stage::CardPaymentBody, Stage::CardBody] {
        let mut game = selected.clone();
        if checkpoint != Stage::ActionChoice {
            apply(&mut game, choose.clone());
            extra_card_play_until(&mut game, |g| {
                g.state.lifecycle.is_empty()
                    && g.state
                        .pending
                        .as_ref()
                        .is_some_and(|p| p.stage == checkpoint)
            });
        }
        return_owned_to_hand(&mut game, 0, CardId::Businessman);
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::TravelingSalesman)
        );
        let before = game.clone();
        let command = if checkpoint == Stage::ActionChoice {
            choose.clone()
        } else {
            Command::Advance
        };
        assert!(
            game.apply("lost-businessman-authority", command).is_err(),
            "Businessman loss at {checkpoint:?} must invalidate the captured extra opportunity"
        );
        assert_eq!(game, before, "rejected {checkpoint:?} must be atomic");
    }
}

#[test]
fn k_traveling_salesman_manufacturer_mixed_workshops_in_both_minor_slots() {
    let mut game = fixture(
        0,
        [
            vec![CardId::TravelingSalesman, CardId::Manufacturer],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut game, 0, CardId::TravelingSalesman);
    activate(&mut game, 0, CardId::Manufacturer);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(crate::farm::FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Clay, 1), (Good::Stone, 2)]);
    crate::set_current_round_space_for_test(&mut game, "major_or_minor");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "major_or_minor".into(),
        },
    );
    extra_card_play_until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 0,
            })
    });
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        },
    );
    for (card, material) in [(CardId::Joinery, Good::Wood), (CardId::Pottery, Good::Clay)] {
        let choose = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: goods(&[(material, 1), (Good::Stone, 1)]),
            },
        };
        extra_card_play_until(&mut game, |g| g.legal_actions().contains(&choose));
        apply(&mut game, choose);
    }
    extra_card_play_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].inventory.is_empty());
    for (card, material) in [(CardId::Joinery, Good::Wood), (CardId::Pottery, Good::Clay)] {
        assert!(game.state.card_table.owned(0).unwrap().contains(&card));
        assert!(!game.state.card_table.major_supply().contains(&card));
        assert_eq!(cards::metadata(card).kind, CardKind::MajorImprovement);
        let fact = game
            .state
            .trace
            .iter()
            .find_map(|event| {
                event
                    .card
                    .as_ref()
                    .filter(|fact| fact.card == card && fact.result.is_some())
            })
            .unwrap();
        assert_eq!(fact.payment, goods(&[(material, 1), (Good::Stone, 1)]));
        let original = fact.original_improvements.as_ref().unwrap();
        assert_eq!(
            original.plan.opportunities,
            vec![
                cards::ImprovementOpportunity::Minor,
                cards::ImprovementOpportunity::Minor
            ]
        );
        assert_eq!(original.sequence_complete, card == CardId::Pottery);
    }
    let source = game
        .state
        .card_table
        .activation(CardId::TravelingSalesman)
        .unwrap();
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source.event_id
        }),
        1
    );
}

#[test]
fn k_traveling_salesman_businessman_tail_consumes_only_when_replaced_slot_succeeds() {
    let mut game = fixture(
        0,
        [
            vec![
                CardId::TravelingSalesman,
                CardId::Businessman,
                CardId::Spices,
                CardId::ClayRoof,
                CardId::FishingRod,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut game, 0, CardId::TravelingSalesman);
    activate(&mut game, 0, CardId::Businessman);
    let activation = game
        .state
        .card_table
        .activation(CardId::TravelingSalesman)
        .unwrap()
        .event_id;
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    extra_card_play_until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 1,
            })
    });
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 1,
        },
    );
    extra_card_play_select(&mut game, CardId::Spices);
    extra_card_play_until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::CardBody)
    });
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    apply(&mut game, Command::Advance);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    let key = extra_card_play_offer(&mut game, CardId::Businessman);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    extra_card_play_select(&mut game, CardId::ClayRoof);
    extra_card_play_until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::CardBody)
    });
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    apply(&mut game, Command::Advance);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    extra_card_play_select(&mut game, CardId::FishingRod);
    extra_card_play_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
}

#[test]
fn k_traveling_salesman_real_lasso_second_original_improvement() {
    let mut game = fixture(
        0,
        [
            vec![CardId::TravelingSalesman, CardId::Lasso],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut game, 0, CardId::TravelingSalesman);
    activate(&mut game, 0, CardId::Lasso);
    game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
    crate::set_current_round_space_for_test(&mut game, "sheep");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sheep".into(),
        },
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::Handoff)
    });
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "starting_player".into(),
    };
    assert!(game.legal_actions().contains(&second));
    apply(&mut game, second);
    extra_card_play_until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 0,
            })
    });
    assert!(matches!(
        game.state.pending.as_ref().unwrap().completion,
        PendingCompletion::PersonPairSecond { .. }
    ));
    apply(
        &mut game,
        Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        },
    );
    extra_card_play_select(&mut game, CardId::Fireplace2);
    extra_card_play_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), None);
    let activation = game
        .state
        .card_table
        .activation(CardId::TravelingSalesman)
        .unwrap();
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation.event_id
        }),
        1
    );
}

#[test]
fn k_traveling_salesman_scholar_and_wintercrafter_grants_keep_their_permission() {
    for source in [CardId::Scholar, CardId::Wintercrafter] {
        let mut game = fixture(
            0,
            [
                vec![
                    CardId::TravelingSalesman,
                    source,
                    CardId::FishingRod,
                    CardId::Spices,
                    CardId::ClayRoof,
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
        );
        activate(&mut game, 0, CardId::TravelingSalesman);
        activate(&mut game, 0, source);
        let source_id = game
            .state
            .card_table
            .activation(CardId::TravelingSalesman)
            .unwrap()
            .event_id;
        if source == CardId::Scholar {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(crate::farm::FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::DirectToStone,
                })
                .unwrap()
                .0;
            game.state.round = 2;
            game.state.phase = Phase::RoundStart;
            let operation = game.operation("round", None).unwrap();
            game.state.lifecycle.push_back(rounds::LifecycleStep::new(
                Phase::RoundStart,
                2,
                &operation,
                Some(Boundary::Start),
                None,
                rounds::LifecycleEffect::None,
            ));
        } else {
            let operation = game.operation("harvest-field", None).unwrap();
            game.state.lifecycle.push_back(rounds::LifecycleStep::new(
                Phase::Harvest,
                1,
                &operation,
                Some(Boundary::After),
                Some(0),
                rounds::LifecycleEffect::None,
            ));
        }
        let key = extra_card_play_offer(&mut game, source);
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        let replacement = Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        };
        assert!(!game.legal_actions().contains(&replacement));
        let before = game.clone();
        assert!(
            game.apply("no-replacement-for-card-grant", replacement)
                .is_err()
        );
        assert_eq!(game, before);
        extra_card_play_select(&mut game, CardId::FishingRod);
        extra_card_play_until(&mut game, |g| g.state.pending.is_none());
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::FishingRod)
        );
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: source_id
            }),
            0
        );
        assert!(
            game.state
                .trace
                .iter()
                .filter_map(|event| event.card.as_ref())
                .filter(|fact| fact.card == CardId::FishingRod)
                .all(|fact| fact.original_improvements.is_none())
        );
    }
}

#[test]
fn k_traveling_salesman_growth_completes_before_minor_becomes_replaceable() {
    let mut game = fixture(
        0,
        [
            vec![CardId::TravelingSalesman],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    activate(&mut game, 0, CardId::TravelingSalesman);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(crate::farm::FarmPlan::Build {
            rooms: vec![crate::farm::CellId::try_from(2).unwrap()],
            stables: vec![],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
    crate::set_current_round_space_for_test(&mut game, "family_growth_then_minor");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_then_minor".into(),
        },
    );
    let replacement = Command::ChooseImprovementReplacement {
        player: 0,
        opportunity_index: 0,
    };
    assert!(!game.legal_actions().contains(&replacement));
    let before = game.clone();
    assert!(
        game.apply("replace-before-growth", replacement.clone())
            .is_err()
    );
    assert_eq!(game, before);
    extra_card_play_until(&mut game, |g| g.legal_actions().contains(&replacement));
    assert_eq!(game.state.players[0].workers.len(), 3);
    apply(&mut game, replacement);
    extra_card_play_select(&mut game, CardId::Fireplace2);
    extra_card_play_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    assert_eq!(game.state.players[0].workers.len(), 3);
}

#[test]
fn k_traveling_salesman_businessman_major_replacement_does_not_grant_minor_tail() {
    for merchant in [false, true] {
        let mut hands = [
            vec![
                CardId::TravelingSalesman,
                CardId::Businessman,
                CardId::ClayRoof,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ];
        if merchant {
            hands[0].push(CardId::Merchant);
        }
        let mut game = fixture(0, hands);
        activate(&mut game, 0, CardId::TravelingSalesman);
        activate(&mut game, 0, CardId::Businessman);
        if merchant {
            activate(&mut game, 0, CardId::Merchant);
        }
        game.state.players[0].inventory = goods(&[(Good::Clay, 5), (Good::Food, 1)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let replacement = Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        };
        extra_card_play_until(&mut game, |g| g.legal_actions().contains(&replacement));
        apply(&mut game, replacement);
        extra_card_play_select(&mut game, CardId::Fireplace2);
        extra_card_play_until(&mut game, |g| {
            g.timing_observation().is_some_and(|timing| {
                timing.choices.iter().any(|choice| {
                    matches!(choice.source_card, CardId::Businessman | CardId::Merchant)
                })
            }) || g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(
            game.timing_observation().is_none_or(|timing| timing
                .choices
                .iter()
                .all(|choice| choice.source_card != CardId::Businessman)),
            "a physically major Fireplace cannot activate Businessman's minor trigger"
        );
        if merchant {
            let key = extra_card_play_offer(&mut game, CardId::Merchant);
            apply(&mut game, Command::ChooseEffect { player: 0, key });
            assert!(
                matches!(game.state.pending.as_ref().unwrap().granted_action.as_ref().unwrap().base_action(),cards::GrantedAction::AdditionalImprovementSequence {opportunities,index:0} if opportunities==&vec![cards::ImprovementOpportunity::Major {major_food_cost:0}])
            );
            extra_card_play_select(&mut game, CardId::Fireplace3);
        }
        extra_card_play_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let owned = game.state.card_table.owned(0).unwrap();
        assert!(owned.contains(&CardId::Fireplace2));
        assert_eq!(owned.contains(&CardId::Fireplace3), merchant);
        assert!(!owned.contains(&CardId::ClayRoof));
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            u32::from(!merchant)
        );
    }
}

#[test]
fn k_traveling_salesman_businessman_manufacturer_workshop_still_qualifies_as_minor() {
    let mut game = fixture(
        0,
        [
            vec![
                CardId::TravelingSalesman,
                CardId::Businessman,
                CardId::Manufacturer,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    for card in [
        CardId::TravelingSalesman,
        CardId::Businessman,
        CardId::Manufacturer,
    ] {
        activate(&mut game, 0, card);
    }
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(crate::farm::FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Stone, 1), (Good::Clay, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let choose = Command::ChooseCard {
        player: 0,
        card: CardId::Joinery,
        cost: CostChoice::ResourceReduction {
            base: Box::new(CostChoice::Resources),
            goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)]),
        },
    };
    extra_card_play_until(&mut game, |g| g.legal_actions().contains(&choose));
    apply(&mut game, choose);
    let key = extra_card_play_offer(&mut game, CardId::Businessman);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    extra_card_play_select(&mut game, CardId::Fireplace2);
    extra_card_play_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    for card in [CardId::Joinery, CardId::Fireplace2] {
        assert!(game.state.card_table.owned(0).unwrap().contains(&card));
    }
    assert_eq!(
        cards::metadata(CardId::Joinery).kind,
        CardKind::MajorImprovement
    );
    assert!(game.state.players[0].inventory.is_empty());
    let source = game
        .state
        .card_table
        .activation(CardId::TravelingSalesman)
        .unwrap();
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source.event_id
        }),
        0
    );
}

#[test]
fn k_traveling_salesman_businessman_merchant_repeats_complete_three_minor_sequence() {
    let minors = [
        CardId::Spices,
        CardId::ClayRoof,
        CardId::FishingRod,
        CardId::BreadPaddle,
        CardId::Lasso,
        CardId::Sawhorse,
    ];
    let mut hands = [
        vec![
            CardId::TravelingSalesman,
            CardId::Businessman,
            CardId::Merchant,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ];
    hands[0].extend(minors);
    let mut game = fixture(0, hands);
    for card in [
        CardId::TravelingSalesman,
        CardId::Businessman,
        CardId::Merchant,
    ] {
        activate(&mut game, 0, card);
    }
    game.state.players[0].inventory = goods(&[(Good::Wood, 4), (Good::Reed, 1), (Good::Food, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let replacement = Command::ChooseImprovementReplacement {
        player: 0,
        opportunity_index: 1,
    };
    extra_card_play_until(&mut game, |g| g.legal_actions().contains(&replacement));
    apply(&mut game, replacement);
    extra_card_play_select(&mut game, CardId::Spices);
    let key = extra_card_play_offer(&mut game, CardId::Businessman);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    extra_card_play_select(&mut game, CardId::ClayRoof);
    extra_card_play_select(&mut game, CardId::FishingRod);
    let key = extra_card_play_offer(&mut game, CardId::Merchant);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    assert!(
        matches!(game.state.pending.as_ref().unwrap().granted_action.as_ref().unwrap().base_action(),cards::GrantedAction::AdditionalImprovementSequence {opportunities,index:0} if opportunities==&vec![cards::ImprovementOpportunity::Minor;3])
    );
    for card in [CardId::BreadPaddle, CardId::Lasso, CardId::Sawhorse] {
        extra_card_play_select(&mut game, card);
    }
    extra_card_play_until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].inventory.is_empty());
    assert!(
        minors
            .into_iter()
            .all(|card| game.state.card_table.owned(0).unwrap().contains(&card))
    );
    let source = game
        .state
        .card_table
        .activation(CardId::TravelingSalesman)
        .unwrap();
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source.event_id
        }),
        1
    );
    assert_eq!(game.state.lifecycle_trace.iter().filter(|event|event.boundary.is_none() && matches!((&event.subject,&event.result),(Some(rounds::LifecycleSubject::AbilityPayment {source,..}),Some(rounds::LifecycleResult::Payment {goods})) if source.card()==CardId::Merchant && goods==&crate::goods(&[(Good::Food,1)]))).count(),1);
}
