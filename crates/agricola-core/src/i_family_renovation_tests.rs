//! Classic I renovation-rank and next-growth contracts.
use super::*;
use crate::farm::{FarmPlan, HouseMaterial};

fn id(n: u32) -> CardId {
    CardId::try_from(n).unwrap()
}
fn own(game: &mut Game, player: usize, card: CardId) {
    own_cards(game, player, &[card]);
}
fn own_cards(game: &mut Game, player: usize, cards: &[CardId]) {
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[player] = cards.to_vec();
    game.state.card_table = CardTable::new(hands).unwrap();
    for &card in cards {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                player,
                card,
                &goods(&[(Good::Food, 100)]),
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
}
fn house(game: &mut Game, player: usize, to: HouseMaterial) {
    let (farm, _) = game.state.players[player]
        .farm
        .plan(FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        })
        .unwrap();
    assert_eq!(farm.material(), to);
    game.state.players[player].farm = farm;
}
#[test]
fn i_family_renovation_printed_definitions_are_executable() {
    for (n, minimum) in [(101222, 4), (101233, 1)] {
        let definition = cards::card(id(n)).expect("classic I occupation is executable");
        assert_eq!(definition.kind, cards::CardKind::Occupation);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        assert!(definition.additional_play_cost.is_empty());
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(cards::metadata(id(n)).min_players, Some(minimum));
    }
}
#[test]
fn i_family_renovation_farm_steward_requires_nonwood_and_keeps_global_limits() {
    let mut game = Game::new(7, 0).unwrap();
    own(&mut game, 0, id(101233));
    assert!(!game.can_grow_family(0, "family_growth_then_minor"));
    house(&mut game, 0, HouseMaterial::Clay);
    assert!(game.can_grow_family(0, "family_growth_then_minor"));
    assert!(!game.can_grow_family(0, "p5_occupation_or_family_growth"));
    game.state.round = 5;
    assert!(game.can_grow_family(0, "p5_occupation_or_family_growth"));
    game.state.players[0].workers = vec![None; 5];
    assert!(!game.can_grow_family(0, "family_growth_then_minor"));
    assert!(!game.can_grow_family(0, "family_growth_without_room"));
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("family-renovation-{}", game.ledger.len()), command)
        .unwrap();
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = actions
            .iter()
            .find(|c| matches!(c, Command::ChooseEffect { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|c| matches!(c, Command::FinishAction { .. }))
            })
            .or_else(|| actions.iter().find(|c| matches!(c, Command::Advance)))
            .cloned()
            .unwrap_or_else(|| panic!("unresolved {actions:?}"));
        apply(game, command);
    }
    panic!("operation did not finish");
}
fn start(game: &mut Game, player: usize, space: &str) {
    crate::schedule_round_space_for_test(game, space);
    game.state.current_player = Some(player);
    game.state.players[player].workers[0] = None;
    for actor in &mut game.state.players {
        for placement in &mut actor.workers {
            if placement.as_deref() == Some(space) {
                *placement = None;
            }
        }
    }
    if !game.state.spaces.iter().any(|s| s.id == space) {
        crate::set_current_round_space_for_test(game, space);
    }
    apply(
        game,
        Command::Place {
            player,
            worker: 0,
            space: space.into(),
        },
    );
    drive(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
}
fn renovation(game: &mut Game, player: usize, route: crate::farm::RenovationRoute) {
    start(game, player, "renovate_then_improvement");
    apply(
        game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player,
            renovation_cost: None,
            room_costs: vec![],
            plan: FarmPlan::Renovate { route },
        },
    );
    drive(game, |g| g.state.pending.is_none());
}
fn stock(game: &mut Game, player: usize) {
    game.state.players[player].inventory =
        goods(&[(Good::Clay, 10), (Good::Stone, 10), (Good::Reed, 10)]);
}
#[test]
fn i_family_renovation_climber_counts_prior_arrivals_independently_after_payment() {
    let mut game = Game::new(7, 0).unwrap();
    stock(&mut game, 1);
    renovation(&mut game, 1, crate::farm::RenovationRoute::NextMaterial);
    renovation(&mut game, 1, crate::farm::RenovationRoute::NextMaterial);
    own(&mut game, 0, id(101222));
    stock(&mut game, 0);
    game.state.players[0].inventory.insert(Good::Stone, 1);
    game.state.players[0].inventory.insert(Good::Wood, 1);
    start(&mut game, 0, "renovate_then_improvement");
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            renovation_cost: None,
            room_costs: vec![],
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
        },
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::FarmAfter)
    });
    assert_eq!(game.state.players[0].inventory[&Good::Clay], 8);
    assert_eq!(
        game.state.players[0].inventory[&Good::Stone],
        1,
        "reward waits until after payment/body"
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
            && g.state.timing_frames.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory[&Good::Stone],
        3,
        "past clay arrival survives other player's stone renovation"
    );
    assert!(game.legal_actions().contains(&Command::ChooseCard {
        player: 0,
        card: CardId::Well,
        cost: CostChoice::Resources
    }));
    apply(&mut game, Command::FinishAction { player: 0 });
    drive(&mut game, |g| g.state.pending.is_none());
    renovation(&mut game, 0, crate::farm::RenovationRoute::NextMaterial);
    assert_eq!(
        game.state.players[0].inventory[&Good::Stone],
        3,
        "pay two stone then independently receive rank-two stone"
    );
}
#[test]
fn i_family_renovation_steward_consumes_only_success_and_keeps_minor_and_newborn() {
    for (space, extra_room) in [
        ("family_growth_then_minor", false),
        ("family_growth_then_minor", true),
        ("family_growth_without_room", false),
    ] {
        let mut game = Game::new(7, 0).unwrap();
        own(&mut game, 0, id(101233));
        house(&mut game, 0, HouseMaterial::Clay);
        if extra_room {
            let (farm, _) = game.state.players[0]
                .farm
                .plan(FarmPlan::Build {
                    rooms: vec![crate::farm::CellId::try_from(2).unwrap()],
                    stables: vec![],
                })
                .unwrap();
            game.state.players[0].farm = farm;
        }
        let activation = game
            .state
            .card_table
            .activation(id(101233))
            .unwrap()
            .event_id;
        crate::set_current_round_space_for_test(&mut game, space);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
        drive(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::FamilyGrowBody)
        });
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: activation
            }),
            0,
            "before/permission must not consume"
        );
        let body = Command::Advance;
        let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let receipt = game.apply("growth-success", body.clone()).unwrap();
        assert_eq!(
            saved.apply("growth-success", body.clone()).unwrap(),
            receipt
        );
        assert_eq!(game, saved);
        let after = game.clone();
        assert_eq!(game.apply("growth-success", body).unwrap(), receipt);
        assert_eq!(game, after);
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: activation
            }),
            1
        );
        assert_eq!(game.state.players[0].workers.len(), 3);
        assert!(game.state.players[0].newborns.contains(&2));
        assert!(
            !game
                .state
                .pending
                .as_ref()
                .unwrap()
                .family_result
                .as_ref()
                .unwrap()
                .requires_room
        );
        if space == "family_growth_then_minor" {
            drive(&mut game, |g| {
                g.state
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.stage == Stage::ActionChoice)
            });
            assert!(
                game.legal_actions()
                    .contains(&Command::FinishAction { player: 0 })
            );
        }
        drive(&mut game, |g| g.state.pending.is_none());
        assert!(!game.can_grow_family(0, "family_growth_then_minor"));
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: activation
            }),
            0
        );
        assert_eq!(game.state.players[0].workers.len(), 2);
    }
}

fn arrival(player: usize, event_id: u64, from: HouseMaterial, direct: bool) -> TraceEntry {
    let mut before = Farm::new();
    if from == HouseMaterial::Clay {
        before = before
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
    }
    let plan = FarmPlan::Renovate {
        route: if direct {
            crate::farm::RenovationRoute::DirectToStone
        } else {
            crate::farm::RenovationRoute::NextMaterial
        },
    };
    let after = before.plan(plan.clone()).unwrap().0;
    TraceEntry {
        action_cause: None,
        work_turn: OperationRef {
            event_id: event_id + 100,
            parent_event_id: None,
            target: "work-turn".into(),
        },
        operation: Some(OperationRef {
            event_id,
            parent_event_id: None,
            target: "house-renovate".into(),
        }),
        stage: Stage::FarmBody,
        boundary: None,
        actor: player,
        space: "farm_grant".into(),
        goods: vec![],
        action_use: None,
        family: None,
        card: None,
        farm: Some(FarmFact {
            pitchfork_reed: Default::default(),
            tower_builder: None,
            rooms_before_remodeler: None,
            stored_reed: None,
            expert_builder_source: None,
            stable_discount: None,
            construction_payment: None,
            borrowed_modifier_source: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            wood_carver_activation: None,
            plan,
            sow_sources: vec![],
            plow_source: None,
            room_costs: vec![],
            renovation_cost: None,
            cost: Inventory::new(),
            result: Some(Box::new(FarmResult {
                before,
                after,
                pasture_change: None,
                sow: None,
            })),
        }),
    }
}
#[test]
fn i_family_renovation_rank_uses_success_order_distinct_actors_and_exact_material() {
    use crate::rule_actions::successful_renovation_rank as rank;
    let first = arrival(1, 20, HouseMaterial::Wood, false);
    let mut duplicate_after = first.clone();
    duplicate_after.stage = Stage::FarmAfter;
    let direct = arrival(2, 90, HouseMaterial::Wood, true);
    let current = arrival(0, 10, HouseMaterial::Wood, false);
    let later = arrival(3, 5, HouseMaterial::Wood, false);
    let trace = vec![
        first.clone(),
        duplicate_after,
        first,
        direct,
        current,
        later,
    ];
    assert_eq!(
        rank(&trace, 10, HouseMaterial::Clay),
        Some(2),
        "preparation ID ordering must not order success"
    );
    assert_eq!(rank(&trace, 90, HouseMaterial::Stone), Some(1));
    assert_eq!(
        rank(&trace, 90, HouseMaterial::Clay),
        None,
        "Conservator never arrives in clay"
    );
    assert_eq!(rank(&trace, 5, HouseMaterial::Clay), Some(3));
    assert_eq!(
        rank(&trace[..4], 10, HouseMaterial::Clay),
        None,
        "no success or undone success gives no rank"
    );
    let mut repeat = trace.clone();
    repeat.push(arrival(0, 99, HouseMaterial::Wood, false));
    assert_eq!(
        rank(&repeat, 99, HouseMaterial::Clay),
        None,
        "one rank per distinct player"
    );
    let mut failed = arrival(4, 200, HouseMaterial::Wood, false);
    failed.farm.as_mut().unwrap().result = None;
    repeat.push(failed);
    repeat.push(arrival(4, 201, HouseMaterial::Wood, false));
    assert_eq!(rank(&repeat, 201, HouseMaterial::Clay), Some(4));
}
#[test]
fn i_family_renovation_growth_failed_body_does_not_consume_steward() {
    let mut game = Game::new(7, 0).unwrap();
    own(&mut game, 0, id(101233));
    house(&mut game, 0, HouseMaterial::Clay);
    crate::set_current_round_space_for_test(&mut game, "family_growth_then_minor");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_then_minor".into(),
        },
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::FamilyGrowBody)
    });
    game.state.players[0].workers.resize(5, None);
    let before = game.clone();
    assert!(game.apply("failed-growth", Command::Advance).is_err());
    assert_eq!(game, before);
    assert!(game.state.source_ability_uses.is_empty());
}

#[test]
fn i_family_renovation_climber_pays_three_two_one_then_nothing() {
    for prior in 0..=3 {
        let mut game = Game::new(7, 0).unwrap();
        for player in 1..=prior {
            stock(&mut game, player);
            renovation(
                &mut game,
                player,
                crate::farm::RenovationRoute::NextMaterial,
            );
        }
        own(&mut game, 0, CardId::SocialClimber);
        stock(&mut game, 0);
        renovation(&mut game, 0, crate::farm::RenovationRoute::NextMaterial);
        assert_eq!(
            game.state.players[0].inventory[&Good::Stone],
            10 + 3 - prior as u32
        );
    }
}
#[test]
fn i_family_renovation_conservator_direct_stone_gets_only_stone_reward() {
    let mut game = Game::new(7, 0).unwrap();
    own_cards(&mut game, 0, &[CardId::SocialClimber, CardId::Conservator]);
    stock(&mut game, 0);
    renovation(&mut game, 0, crate::farm::RenovationRoute::DirectToStone);
    assert_eq!(
        game.state.players[0].inventory[&Good::Stone],
        11,
        "two stone paid then three received once"
    );
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Stone);
}
#[test]
fn i_family_renovation_growth_in_wood_does_not_consume_later_eligibility() {
    let mut game = Game::new(7, 0).unwrap();
    own(&mut game, 0, CardId::FarmSteward);
    crate::set_current_round_space_for_test(&mut game, "family_growth_without_room");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_without_room".into(),
        },
    );
    drive(&mut game, |g| g.state.pending.is_none());
    let activation = game
        .state
        .card_table
        .activation(CardId::FarmSteward)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    house(&mut game, 0, HouseMaterial::Clay);
    assert!(game.can_grow_family(0, "family_growth_then_minor"));
}

#[test]
fn i_family_renovation_climber_play_does_not_reward_past_owner_renovation() {
    let mut game = Game::new(7, 0).unwrap();
    stock(&mut game, 0);
    renovation(&mut game, 0, crate::farm::RenovationRoute::NextMaterial);
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::SocialClimber];
    game.state.card_table = CardTable::new(hands).unwrap();
    game.state.players[0].inventory.insert(Good::Food, 3);
    start(&mut game, 0, "occupation");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::SocialClimber,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |g| g.state.pending.is_none());
    assert_eq!(game.state.players[0].inventory[&Good::Stone], 10);
    renovation(&mut game, 0, crate::farm::RenovationRoute::NextMaterial);
    assert_eq!(game.state.players[0].inventory[&Good::Stone], 11);
}
