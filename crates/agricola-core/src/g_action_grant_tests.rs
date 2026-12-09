//! Classic G finite stock and ordinary paid card opportunities.
use super::*;
use crate::farm::FarmPlan;

#[test]
fn g_oldest_occupation_printed_identity() {
    let oldest = card(108042);
    let definition = cards::card(oldest).expect("complete G042 occupation");
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(oldest).min_players, Some(4));
    assert!(CardId::IMPLEMENTED.contains(&oldest));
}

fn card(id: u32) -> CardId {
    CardId::try_from(id).unwrap()
}
#[track_caller]
fn apply(game: &mut Game, command: Command) {
    let summary = format!("{command:?}");
    game.apply(&format!("g-grants-{}", game.ledger.len()), command)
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
        legal.iter().find(|command| matches!(command, Command::Advance | Command::FinishAction { .. })).cloned()
            .or_else(|| ["day_laborer", "fishing", "reed_bank", "clay_pit", "forest", "p5_wood_4", "p5_clay_3", "p5_reed_stone_wood"].into_iter().find_map(|space| legal.iter().find(|command| matches!(command, Command::Place { space: actual, .. } if actual == space))).cloned())
            .or_else(|| game.recommend()).expect("the G route can continue")
    };
    apply(game, command);
}
#[track_caller]
fn until(game: &mut Game, predicate: impl Fn(&Game) -> bool) {
    for _ in 0..700 {
        if predicate(game) {
            return;
        }
        progress(game);
    }
    panic!("bounded G card resolution");
}
fn fixture(hands: [Vec<CardId>; PLAYER_COUNT], active: &[(usize, CardId)]) -> Game {
    fixture_with_seed(781, hands, active)
}
fn fixture_with_seed(
    seed: u64,
    hands: [Vec<CardId>; PLAYER_COUNT],
    active: &[(usize, CardId)],
) -> Game {
    let mut game = Game::new(seed, 0).unwrap();
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 10),
            (Good::Clay, 10),
            (Good::Wood, 10),
            (Good::Stone, 10),
            (Good::Reed, 10),
        ]);
    }
    for &(owner, id) in active {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                owner,
                id,
                &game.state.players[owner].inventory,
                CostChoice::Resources,
                game.card_play_conditions(owner, Some(0)),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game
}
fn place(game: &mut Game, player: usize, space: &str) {
    game.state.current_player = Some(player);
    apply(
        game,
        Command::Place {
            player,
            worker: 0,
            space: space.into(),
        },
    );
}
fn select_card(game: &mut Game, player: usize, id: CardId) {
    until(game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseCard { player: actor, card, .. } if *actor == player && *card == id))
    });
    apply(
        game,
        Command::ChooseCard {
            player,
            card: id,
            cost: CostChoice::Resources,
        },
    );
}

#[test]
fn g_action_grants_three_complete_classic_occupations() {
    for (numeric, players) in [(108012, 1), (108018, 3), (108025, 1)] {
        let id = card(numeric);
        let definition = cards::card(id).expect("complete G occupation");
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(cards::metadata(id).min_players, Some(players));
        assert!(CardId::IMPLEMENTED.contains(&id));
    }
}

#[test]
fn g_action_grants_carrot_farmer_buys_only_from_the_printed_plough_space() {
    let carrot = card(108012);
    let mut game = fixture(
        [vec![carrot], vec![], vec![], vec![], vec![]],
        &[(0, carrot)],
    );
    place(&mut game, 0, "plow_field");
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let plan = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseFarm { .. }))
        .unwrap();
    apply(&mut game, plan);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == carrot)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == carrot)
        .unwrap()
        .key;
    let command = Command::ChooseEffect { player: 0, key };
    game.apply("buy-carrot", command.clone()).unwrap();
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&9));
    assert_eq!(
        game.card_stock_observations()[0].goods,
        vec![Good::Vegetable; 2]
    );
    let completed = game.clone();
    game.apply("buy-carrot", command).unwrap();
    assert!(game == completed, "retry changed the complete game");
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result, Some(rounds::LifecycleResult::AbilityReceipt { goods, from: GoodsSource::CardStock { .. }, .. }) if goods.get(&Good::Vegetable) == Some(&1))));
}

#[test]
fn g_action_grants_fishermans_apprentice_pays_actor_then_plays_without_extra_fee() {
    let apprentice = card(108018);
    let mut game = fixture(
        [
            vec![apprentice, CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, apprentice)],
    );
    let actor_food = game.state.players[1].inventory[&Good::Food];
    let fishing_food = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "fishing")
        .unwrap()
        .accumulation[&Good::Food];
    place(&mut game, 1, "fishing");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == apprentice)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == apprentice)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    select_card(&mut game, 0, CardId::Woodcutter);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 9);
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        actor_food + fishing_food + 1
    );
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    let payments: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result, Some(rounds::LifecycleResult::PlayerTransfer { recipient: 1, goods }) if goods.get(&Good::Food) == Some(&1))).collect();
    assert_eq!(payments.len(), 1);
}

#[test]
fn g_action_grants_businesswoman_plays_ordered_major_and_minor_at_normal_costs() {
    let woman = card(108025);
    let mut game = fixture(
        [vec![woman, CardId::Spices], vec![], vec![], vec![], vec![]],
        &[],
    );
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, woman);
    select_card(&mut game, 0, CardId::Fireplace2);
    let encoded = serde_json::to_string(&game).unwrap();
    let mut resumed: Game = serde_json::from_str(&encoded).unwrap();
    select_card(&mut game, 0, CardId::Spices);
    select_card(&mut resumed, 0, CardId::Spices);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    until(&mut resumed, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game == resumed, "resumed sequence diverged");
    let fireplace = game
        .state
        .trace
        .iter()
        .find_map(|event| {
            (event.stage == Stage::CardBody)
                .then_some(event.card.as_ref())
                .flatten()
                .filter(|fact| fact.card == CardId::Fireplace2)
        })
        .expect("successful ordinary Fireplace purchase");
    assert_eq!(fireplace.payment, goods(&[(Good::Clay, 2)]));
    assert_eq!(game.state.players[0].inventory[&Good::Clay], 8);
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Spices)
    );
}

#[test]
fn g_action_grants_normal_e_g_deal_save_retry_undo_and_public_record() {
    let carrot = card(108012);
    let mut game = (0..128)
        .map(|seed| Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap())
        .find(|game| game.state.card_table.hand(0).unwrap().contains(&carrot))
        .expect("normal E/G deal contains Carrot Farmer");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    select_card(&mut game, 0, carrot);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::CardBody)
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("normal-carrot-body", Command::Advance).unwrap();
    assert_eq!(
        game.apply("normal-carrot-body", Command::Advance).unwrap(),
        receipt
    );
    restored
        .apply("normal-carrot-body", Command::Advance)
        .unwrap();
    assert!(game == restored, "restored card Body diverged");
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    until(&mut game, |game| {
        game.state.current_player == Some(0) && settled(game)
    });
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "plow_field".into(),
        },
    );
    plow(&mut game);
    until(&mut game, |game| offered(game, carrot));
    let command = Command::ChooseEffect {
        player: 0,
        key: effect_key(&game, carrot),
    };
    let mut resumed: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    resumed.validate().unwrap();
    let receipt = game
        .apply("normal-carrot-purchase", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-carrot-purchase", command.clone())
            .unwrap(),
        receipt
    );
    assert!(game == once, "purchase retry changed the complete game");
    resumed.apply("normal-carrot-purchase", command).unwrap();
    until(&mut game, settled);
    until(&mut resumed, settled);
    assert!(game == resumed, "restored purchase diverged");
    assert_eq!(stock(&game, 0, carrot), 2);
    game.validate().unwrap();
    assert_replay(&game);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "undo did not restore the placement boundary"
    );
    assert_eq!(stock(&game, 0, carrot), 3);
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn offered(game: &Game, source: CardId) -> bool {
    game.timing_observation().is_some_and(|timing| {
        timing
            .choices
            .iter()
            .any(|choice| choice.source_card == source)
    })
}

fn effect_key(game: &Game, source: CardId) -> BoundaryKey {
    game.timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == source)
        .unwrap()
        .key
}

fn stock(game: &Game, owner: usize, source: CardId) -> usize {
    game.card_stock_observations()
        .into_iter()
        .find(|stock| stock.owner == owner && stock.card == source)
        .unwrap()
        .goods
        .len()
}

fn plow(game: &mut Game) {
    until(game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Plow { .. },
                    ..
                }
            )
        })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Plow { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(game, command);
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

fn borrow(game: &mut Game, owner: usize, copied: CardId) {
    until(game, |game| offered(game, CardId::JackOfAllTrades));
    let key = effect_key(game, CardId::JackOfAllTrades);
    apply(
        game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BorrowOccupation {
                owner,
                card: copied,
            },
        },
    );
    until(game, |game| {
        game.state.card_table.occupation_lease().is_some()
    });
}

#[test]
fn g_action_grants_carrot_stock_has_three_purchases_and_a_fourth_plow_does_not_refill_it() {
    let carrot = card(108012);
    let mut game = fixture(
        [vec![carrot], vec![], vec![], vec![], vec![]],
        &[(0, carrot)],
    );
    for index in 0..4 {
        if index > 0 {
            until(&mut game, |game| {
                game.state.round == index + 1
                    && game.state.current_player == Some(0)
                    && settled(game)
            });
        }
        place(&mut game, 0, "plow_field");
        plow(&mut game);
        if index < 3 {
            until(&mut game, |game| offered(game, carrot));
            let key = effect_key(&game, carrot);
            apply(&mut game, Command::ChooseEffect { player: 0, key });
            until(&mut game, settled);
            assert_eq!(stock(&game, 0, carrot), 2 - index as usize);
        } else {
            until(&mut game, |game| {
                assert!(
                    !offered(game, carrot),
                    "the exhausted stock offered a fourth vegetable"
                );
                settled(game)
            });
        }
    }
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&3)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&7));
}

#[test]
fn g_action_grants_carrot_excludes_other_owners_other_spaces_and_card_plowing() {
    let carrot = card(108012);
    for route in 0..3 {
        let mut game = fixture(
            [vec![carrot, CardId::Field], vec![], vec![], vec![], vec![]],
            &[(0, carrot)],
        );
        match route {
            0 => place(&mut game, 1, "plow_field"),
            1 => {
                crate::set_current_round_space_for_test(&mut game, "plow_and_sow");
                place(&mut game, 0, "plow_and_sow");
            }
            _ => {
                place(&mut game, 0, "starting_player");
                select_card(&mut game, 0, CardId::Field);
            }
        }
        plow(&mut game);
        until(&mut game, |game| {
            assert!(
                !offered(game, carrot),
                "route {route}: a different plowing event triggered Carrot Farmer"
            );
            settled(game)
        });
        assert_eq!(stock(&game, 0, carrot), 3);
        assert!(
            !game.state.players[0]
                .inventory
                .contains_key(&Good::Vegetable)
        );
    }
}

#[test]
fn g_action_grants_carrot_repeated_real_borrows_keep_borrower_stock_separate_from_lender() {
    let carrot = card(108012);
    let mut game = fixture(
        [
            vec![CardId::JackOfAllTrades],
            vec![],
            vec![carrot],
            vec![],
            vec![],
        ],
        &[(0, CardId::JackOfAllTrades), (2, carrot)],
    );
    let mut previous_lease = None;
    for round in 1..=2 {
        if round > 1 {
            until(&mut game, |game| {
                game.state.round == round && game.state.current_player == Some(0) && settled(game)
            });
        }
        let lender_inventory = game.state.players[2].inventory.clone();
        place(&mut game, 0, "plow_field");
        borrow(&mut game, 2, carrot);
        let lease = game.state.card_table.occupation_lease().unwrap();
        if let Some(previous) = previous_lease {
            assert_ne!(lease.source.event_id, previous);
        }
        previous_lease = Some(lease.source.event_id);
        assert_eq!(stock(&game, 0, carrot), 4 - round as usize);
        assert_eq!(stock(&game, 2, carrot), 3);
        plow(&mut game);
        until(&mut game, |game| offered(game, carrot));
        let key = effect_key(&game, carrot);
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        until(&mut game, |game| {
            game.state.players[0]
                .inventory
                .get(&Good::Vegetable)
                .copied()
                .unwrap_or(0)
                == u32::from(round)
        });
        assert_eq!(stock(&game, 0, carrot), 3 - round as usize);
        assert_eq!(stock(&game, 2, carrot), 3);
        let stock_source = lease.rule_source().stock();
        assert_eq!(stock_source, lease.source.jack);
        assert_eq!(lease.rule_source().physical(), lease.source.copied);
        assert_ne!(stock_source, lease.source.copied);
        assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(&event.result,
            Some(rounds::LifecycleResult::AbilityReceipt { source, from: GoodsSource::CardStock { card: id, activation_event_id }, .. })
                if source.source == lease.rule_source() && *id == stock_source.card && *activation_event_id == stock_source.activation_event_id)));
        until(&mut game, settled);
        assert!(game.state.card_table.occupation_lease().is_none());
        assert_eq!(game.state.players[2].inventory, lender_inventory);
    }
    assert!(
        !game.state.players[2]
            .inventory
            .contains_key(&Good::Vegetable)
    );
}

#[test]
fn g_action_grants_apprentice_requires_other_fishing_food_and_an_occupation_in_hand() {
    let apprentice = card(108018);
    for case in 0..3 {
        let mut hand = vec![apprentice];
        if case != 2 {
            hand.push(CardId::Woodcutter);
        }
        let mut game = fixture([hand, vec![], vec![], vec![], vec![]], &[(0, apprentice)]);
        if case == 1 {
            game.state.players[0].inventory.clear();
        }
        place(&mut game, usize::from(case != 0), "fishing");
        until(&mut game, |game| {
            assert!(
                !offered(game, apprentice),
                "case {case}: an ineligible paid occupation was offered"
            );
            settled(game)
        });
        assert!(!game.state.lifecycle_trace.iter().any(|event| matches!(
            event.result,
            Some(rounds::LifecycleResult::PlayerTransfer { .. })
        )));
        assert!(
            !game
                .state
                .card_table
                .active_owned(0)
                .unwrap()
                .contains(&CardId::Woodcutter)
        );
    }
}

#[test]
fn g_action_grants_apprentice_real_borrow_finishes_when_occupation_body_discards_jack() {
    let apprentice = card(108018);
    let mut game = fixture(
        [
            vec![CardId::JackOfAllTrades, CardId::Woodcutter],
            vec![],
            vec![apprentice],
            vec![],
            vec![],
        ],
        &[(0, CardId::JackOfAllTrades), (2, apprentice)],
    );
    let actor_before = game.state.players[1].inventory[&Good::Food];
    let fishing = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "fishing")
        .unwrap()
        .accumulation[&Good::Food];
    place(&mut game, 1, "fishing");
    borrow(&mut game, 2, apprentice);
    until(&mut game, |game| offered(game, apprentice));
    let key = effect_key(&game, apprentice);
    let command = Command::ChooseEffect { player: 0, key };
    let accepted = game
        .apply("borrowed-apprentice-transfer", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("borrowed-apprentice-transfer", command).unwrap(),
        accepted
    );
    assert!(game == once, "transfer retry changed the complete game");
    select_card(&mut game, 0, CardId::Woodcutter);
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardBody)
    });
    apply(&mut game, Command::Advance);
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    assert!(game.state.card_table.occupation_lease().is_none());
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&8));
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        Some(&(actor_before + fishing + 1))
    );
    assert_eq!(game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result, Some(rounds::LifecycleResult::PlayerTransfer { recipient: 1, goods }) if *goods == super::goods(&[(Good::Food, 1)]))).count(), 1);
}

#[test]
fn g_action_grants_apprentice_rejects_a_stale_offer_after_real_funding_conversion() {
    let apprentice = card(108018);
    let mut game = fixture(
        [
            vec![apprentice, CardId::SeedMaster, CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, apprentice), (0, CardId::SeedMaster)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 1), (Good::Grain, 1)]);
    place(&mut game, 1, "fishing");
    until(&mut game, |game| offered(game, apprentice));
    let key = effect_key(&game, apprentice);
    let conversion = Command::ConvertCard {
        player: 0,
        card: CardId::SeedMaster,
        recipe_index: 0,
        units: 1,
    };
    assert!(game.legal_actions().contains(&conversion));
    apply(&mut game, conversion);
    until(&mut game, |game| game.timing_observation().is_some());
    assert!(!offered(&game, apprentice));
    reject(
        &mut game,
        "unfunded-apprentice",
        Command::ChooseEffect { player: 0, key },
    );
    until(&mut game, settled);
    assert!(!game.state.lifecycle_trace.iter().any(|event| matches!(
        event.result,
        Some(rounds::LifecycleResult::PlayerTransfer { .. })
    )));
}

#[test]
fn g_action_grants_businesswoman_can_stop_or_buy_with_current_cost_supply_and_prerequisites() {
    let woman = card(108025);
    let mut game = fixture(
        [
            vec![woman, CardId::Spices, CardId::Beanfield],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[],
    );
    game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, woman);
    until(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::FinishAction { player: 0 })
            && game.state.pending.as_ref().is_some_and(|pending| {
                matches!(
                    pending.completion,
                    PendingCompletion::ImmediateCardEffect { .. }
                )
            })
    });
    let mut decline = game.clone();
    apply(&mut decline, Command::FinishAction { player: 0 });
    until(&mut decline, settled);
    assert_eq!(
        decline
            .state
            .card_table
            .active_owned(0)
            .unwrap()
            .into_iter()
            .filter(|&id| cards::metadata(id).kind != cards::CardKind::Occupation)
            .count(),
        0
    );
    reject(
        &mut game,
        "woman-prerequisite",
        Command::ChooseCard {
            player: 0,
            card: CardId::Beanfield,
            cost: CostChoice::Resources,
        },
    );
    select_card(&mut game, 0, CardId::Fireplace2);
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    reject(
        &mut game,
        "woman-major-already-bought",
        Command::ChooseCard {
            player: 0,
            card: CardId::Fireplace2,
            cost: CostChoice::Resources,
        },
    );
    let unaffordable = Command::ChooseCard {
        player: 0,
        card: CardId::Fireplace3,
        cost: CostChoice::Resources,
    };
    assert!(!game.legal_actions().contains(&unaffordable));
    reject(&mut game, "woman-unaffordable-major", unaffordable);
    select_card(&mut game, 0, CardId::Spices);
    until(&mut game, settled);
    assert!(game.state.players[0].inventory.is_empty());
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
            .contains(&CardId::Spices)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Beanfield)
    );
}

fn jack_retires_businesswoman(nested: bool) -> Game {
    let woman = card(108025);
    let mut game = fixture(
        [
            vec![
                woman,
                CardId::Schoolhouse,
                CardId::JackOfAllTrades,
                CardId::ExtraEffort,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Schoolhouse)],
    );
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, woman);
    if nested {
        select_card(&mut game, 0, CardId::ExtraEffort);
    }
    until(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::UseSchoolhouse { player: 0 })
    });
    apply(&mut game, Command::UseSchoolhouse { player: 0 });
    select_card(&mut game, 0, CardId::JackOfAllTrades);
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
            .contains(&woman)
    );
    apply(&mut game, Command::Advance);
    assert!(!game.state.card_table.owned(0).unwrap().contains(&woman));
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Schoolhouse)
    );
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
        if nested {
            cards::ImprovementOpportunity::Major { major_food_cost: 0 }
        } else {
            cards::ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 }
        }
    );
    game
}

#[test]
fn g_action_grants_businesswoman_each_original_slot_can_pay_one_nonrecursive_merchant_repeat() {
    let woman = card(108025);
    let mut game = fixture(
        [
            vec![woman, CardId::Merchant, CardId::Spices, CardId::BakingTray],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Merchant)],
    );
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, woman);
    for (index, original, repeat) in [
        (0, CardId::Fireplace2, CardId::Spices),
        (1, CardId::Fireplace3, CardId::BakingTray),
    ] {
        select_card(&mut game, 0, original);
        until(&mut game, |game| offered(game, CardId::Merchant));
        let key = effect_key(&game, CardId::Merchant);
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        until(&mut game, |game| {
            game.legal_actions().iter().any(
                |command| matches!(command, Command::ChooseCard { card, .. } if *card == repeat),
            )
        });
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
            matches!(action, cards::GrantedAction::AdditionalImprovementSequence { opportunities, index: 0 } if *opportunities == vec![cards::ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 }]),
            "Merchant repeated more than the current original slot"
        );
        select_card(&mut game, 0, repeat);
        until(&mut game, |game| {
            assert!(
                !offered(game, CardId::Merchant),
                "an additional leaf recursively offered Merchant"
            );
            if index == 0 {
                game.state.lifecycle.is_empty()
                    && game.state.pending.as_ref().is_some_and(|pending| {
                        pending.stage == Stage::ActionChoice
                            && matches!(
                                pending
                                    .granted_action
                                    .as_ref()
                                    .map(cards::GrantedAction::base_action),
                                Some(cards::GrantedAction::OriginalImprovementSequence {
                                    index: 1,
                                    ..
                                })
                            )
                    })
            } else {
                settled(game)
            }
        });
    }
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&7));
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&5));
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&9));
    for id in [
        CardId::Fireplace2,
        CardId::Fireplace3,
        CardId::Spices,
        CardId::BakingTray,
    ] {
        assert!(game.state.card_table.owned(0).unwrap().contains(&id));
    }
    let originals = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::CardBody)
        .filter_map(|event| event.card.as_ref())
        .filter(|fact| matches!(fact.card, CardId::Fireplace2 | CardId::Fireplace3))
        .collect::<Vec<_>>();
    assert_eq!(originals.len(), 2);
    for fact in originals {
        assert_eq!(
            fact.original_improvements
                .as_ref()
                .unwrap()
                .plan
                .opportunities,
            vec![cards::ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 }]
        );
    }
}

#[test]
fn g_action_grants_businesswoman_committed_school_occupation_finishes_after_jack_discards_source() {
    let mut game = jack_retires_businesswoman(false);
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::CardBody)
            .count(),
        2
    );
}

#[test]
fn g_action_grants_businesswoman_committed_extra_effort_finishes_after_inner_jack_discards_ancestor()
 {
    let mut game = jack_retires_businesswoman(true);
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::ExtraEffort)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::CardBody)
            .count(),
        3
    );
}

#[test]
fn g_action_grants_borrowing_businesswoman_does_not_repeat_the_own_play_sequence() {
    let woman = card(108025);
    let mut game = fixture(
        [
            vec![CardId::JackOfAllTrades, CardId::Spices],
            vec![],
            vec![woman],
            vec![],
            vec![],
        ],
        &[(0, CardId::JackOfAllTrades), (2, woman)],
    );
    place(&mut game, 0, "forest");
    borrow(&mut game, 2, woman);
    until(&mut game, |game| {
        assert!(
            game.state.pending.as_ref().is_none_or(|pending| !matches!(
                pending.completion,
                PendingCompletion::ImmediateCardEffect { .. }
            )),
            "borrowing repeated Businesswoman's own-play instruction"
        );
        settled(game)
    });
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Spices)
    );
}

#[test]
fn g_action_grants_committed_school_snitch_keeps_merchant_repeat_after_businesswoman_is_face_down()
{
    let woman = card(108025);
    let mut game = fixture(
        [
            vec![woman, CardId::Schoolhouse, CardId::Merchant, CardId::Snitch],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Schoolhouse), (0, CardId::Merchant)],
    );
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, woman);
    until(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::UseSchoolhouse { player: 0 })
    });
    apply(&mut game, Command::UseSchoolhouse { player: 0 });
    select_card(&mut game, 0, CardId::Snitch);
    until(&mut game, |game| offered(game, CardId::Snitch));
    let operation = game.timing_observation().unwrap().operation;
    let key = effect_key(&game, CardId::Snitch);
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::DeactivateOccupation {
                card: woman,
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
            .contains(&woman)
    );
    assert!(game.state.card_table.owned(0).unwrap().contains(&woman));
    until(&mut game, |game| {
        settled(game)
            || game.timing_observation().is_some_and(|timing| {
                timing.operation == operation && timing.boundary == Boundary::After
            })
    });
    assert!(
        offered(&game, CardId::Merchant),
        "the committed original slot lost its Merchant repeat when Businesswoman turned face down"
    );
    let key = effect_key(&game, CardId::Merchant);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    select_card(&mut game, 0, CardId::Fireplace2);
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&12));
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&8));
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::CardBody)
            .count(),
        3
    );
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
        let mut rebuilt = replay.game().observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        rebuilt.undo_available_for = None;
        rebuilt.undo_barrier_warning = None;
        assert!(
            serde_json::to_value(live).unwrap() == serde_json::to_value(rebuilt).unwrap(),
            "viewer {viewer}: replay changed the observation"
        );
    }
}

#[test]
fn g_action_grants_apprentice_preserves_printed_cost_and_before_payment_receipts_without_teacher_discount()
 {
    let apprentice = CardId::FishermansApprentice;
    let mut game = fixture(
        [
            vec![
                apprentice,
                CardId::Patron,
                CardId::SeedMaster,
                CardId::Bookshelf,
                CardId::Chief,
            ],
            vec![],
            vec![CardId::TeacherOfNations],
            vec![],
            vec![],
        ],
        &[
            (0, apprentice),
            (0, CardId::Patron),
            (0, CardId::SeedMaster),
            (0, CardId::Bookshelf),
            (2, CardId::TeacherOfNations),
        ],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    let teacher_food = game.state.players[2].inventory[&Good::Food];
    let actor_food = game.state.players[1].inventory[&Good::Food];
    let fishing_food = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "fishing")
        .unwrap()
        .accumulation[&Good::Food];
    place(&mut game, 1, "fishing");
    until(&mut game, |game| offered(game, apprentice));
    let key = effect_key(&game, apprentice);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Chief,
                    ..
                }
            )
        })
    });
    assert!(
        !game.legal_actions().iter().any(|command| matches!(
            command,
            Command::ChooseCard {
                card: CardId::Chief,
                cost: CostChoice::OccupationFeeDiscount { .. },
                ..
            }
        )),
        "a free occupation fee offered a Teacher discount against the external transfer or printed cost"
    );
    select_card(&mut game, 0, CardId::Chief);
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Chief)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        Some(&(actor_food + fishing_food + 1))
    );
    assert_eq!(
        game.state.players[2].inventory.get(&Good::Food),
        Some(&teacher_food)
    );
    assert!(
        game.state
            .trace
            .iter()
            .any(|event| event.stage == Stage::CardBody
                && event
                    .card
                    .as_ref()
                    .is_some_and(|fact| fact.card == CardId::Chief
                        && fact.payment.get(&Good::Food) == Some(&2)))
    );
    for source_card in [CardId::Patron, CardId::Bookshelf] {
        assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(&event.result,
            Some(rounds::LifecycleResult::AbilityReceipt { source, .. }) if source.card() == source_card)));
    }
}

#[test]
fn g_baking_two_complete_classic_occupations() {
    for numeric in [108009, 108011] {
        let id = card(numeric);
        let definition = cards::card(id).expect("complete G baking occupation");
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        assert_eq!(definition.printed_points, 0);
        assert!(CardId::IMPLEMENTED.contains(&id));
    }
}

#[test]
fn g_baking_daughter_plays_from_her_own_hand_for_free_then_bakes() {
    let daughter = card(108009);
    let mut game = fixture(
        [
            vec![daughter, CardId::SimpleFireplace],
            vec![CardId::MasterBaker],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::SimpleFireplace)],
    );
    game.state.players[0].inventory.insert(Good::Grain, 1);
    place(&mut game, 1, "occupation");
    select_card(&mut game, 1, CardId::MasterBaker);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == daughter)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == daughter)
        .unwrap()
        .key;
    assert!(matches!(key, abilities::BoundaryKey::HandAbility { .. }));
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    select_card(&mut game, 0, daughter);
    until(&mut game, |game| game.baking_observation().is_some());
    assert_eq!(game.state.players[0].inventory[&Good::Food], 10);
    let bake = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::BeginBake {
                    card: CardId::SimpleFireplace,
                    units: 1,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, bake);
    until(&mut game, |game| {
        game.baking_observation()
            .is_some_and(|bake| bake.baked_grain == 1)
    });
    apply(&mut game, Command::FinishBake { player: 0 });
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 12);
    assert!(
        game.state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&daughter)
    );
    assert!(!game.state.card_table.hand(0).unwrap().contains(&daughter));
}

#[test]
fn g_baking_daughter_uses_occupied_grain_without_reusing_own_space() {
    let daughter = card(108009);
    let mut game = fixture(
        [vec![daughter], vec![], vec![], vec![], vec![]],
        &[(0, daughter)],
    );
    place(&mut game, 1, "grain_seeds");
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    place(&mut game, 0, "grain_seeds");
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    game.state.current_player = Some(0);
    assert!(!game.legal_actions().contains(&Command::Place {
        player: 0,
        worker: 1,
        space: "grain_seeds".into()
    }));
}

#[test]
fn g_baking_carrot_cake_conversion_bakes_once_after_the_actual_batch() {
    let cake = card(108011);
    let mut game = fixture(
        [
            vec![cake, CardId::SimpleFireplace],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, cake), (0, CardId::SimpleFireplace)],
    );
    game.state.players[0].inventory.insert(Good::Vegetable, 2);
    game.state.players[0].inventory.insert(Good::Grain, 1);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: cake,
            recipe_index: 0,
            units: 2,
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == cake)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == cake)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| game.baking_observation().is_some());
    let bake = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::BeginBake {
                    card: CardId::SimpleFireplace,
                    units: 1,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, bake);
    until(&mut game, |game| {
        game.baking_observation()
            .is_some_and(|bake| bake.baked_grain == 1)
    });
    apply(&mut game, Command::FinishBake { player: 0 });
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game.baking_observation().is_none()
            && game.timing_observation().is_none()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 16);
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| matches!(event.result, Some(rounds::LifecycleResult::Baking { .. })))
            .map(|event| event.operation.event_id)
            .collect::<BTreeSet<_>>()
            .len(),
        1
    );
}

#[test]
fn g_baking_carrot_cake_accepts_base_vegetable_conversion_and_save_retry() {
    let cake = card(108011);
    let mut game = fixture(
        [
            vec![cake, CardId::SimpleFireplace],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, cake), (0, CardId::SimpleFireplace)],
    );
    game.state.players[0].inventory.insert(Good::Vegetable, 1);
    game.state.players[0].inventory.insert(Good::Grain, 1);
    apply(
        &mut game,
        Command::ConvertRaw {
            player: 0,
            good: Good::Vegetable,
            amount: 1,
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == cake)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == cake)
        .unwrap()
        .key;
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let command = Command::ChooseEffect { player: 0, key };
    let receipt = game.apply("raw-vegetable-bake", command.clone()).unwrap();
    assert_eq!(
        game.apply("raw-vegetable-bake", command.clone()).unwrap(),
        receipt
    );
    restored.apply("raw-vegetable-bake", command).unwrap();
    assert_eq!(game, restored);
    until(&mut game, |game| game.baking_observation().is_some());
    apply(&mut game, Command::FinishBake { player: 0 });
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game.baking_observation().is_none()
            && game.timing_observation().is_none()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 11);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
}

fn animal_farmer_points(farm: Farm, extra: &[CardId], housing: Vec<farm::AnimalPlacement>) -> i64 {
    let farmer = card(108002);
    let hand: Vec<_> = [farmer, CardId::Woodcutter, CardId::ReedCollector]
        .into_iter()
        .chain(extra.iter().copied())
        .collect();
    let active: Vec<_> = hand.iter().take(3).map(|&card| (0, card)).collect();
    let mut game = fixture([hand, vec![], vec![], vec![], vec![]], &active);
    game.state.players[0].farm = farm;
    game.state.players[0].housing = housing;
    for placement in &game.state.players[0].housing.clone() {
        *game.state.players[0]
            .inventory
            .entry(placement.animal.good())
            .or_default() += placement.count;
    }
    for &id in extra {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                id,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, Some(0)),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    let with = game.calculate_outcome().scores[0].cards;
    let activation = game.state.card_table.activation(farmer).unwrap().event_id;
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, farmer, activation, cause)
        .unwrap();
    with - game.calculate_outcome().scores[0].cards
}

#[test]
fn g_scoring_animal_farmer_uses_effective_pasture_capacity_and_nonempty_all_full() {
    let cell = farm::CellId::new(2, 0).unwrap();
    for (stable, extra, full) in [
        (false, vec![], 2),
        (true, vec![], 4),
        (false, vec![CardId::DrinkingTrough], 4),
        (false, vec![CardId::ShepherdsPipe], 4),
    ] {
        let mut farm = Farm::new();
        if stable {
            farm = farm
                .plan(farm::FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![cell],
                })
                .unwrap()
                .0;
        }
        farm = farm
            .plan(farm::FarmPlan::Fence {
                edges: cell.edges().into(),
            })
            .unwrap()
            .0;
        let housed = |count| {
            vec![farm::AnimalPlacement {
                pen: farm::AnimalPen::Pasture { anchor: cell },
                animal: farm::Animal::Sheep,
                count,
            }]
        };
        assert_eq!(animal_farmer_points(farm.clone(), &extra, housed(full)), 2);
        assert_eq!(animal_farmer_points(farm, &extra, housed(full - 1)), 0);
    }
    assert_eq!(animal_farmer_points(Farm::new(), &[], vec![]), 0);
}

#[test]
fn g_scoring_animal_farmer_counts_card_pastures_and_never_fills_forest() {
    let yard = farm::AnimalPlacement {
        pen: farm::AnimalPen::Card {
            card: CardId::AnimalYard,
        },
        animal: farm::Animal::Sheep,
        count: 2,
    };
    assert_eq!(
        animal_farmer_points(Farm::new(), &[CardId::AnimalYard], vec![yard.clone()]),
        2
    );
    assert_eq!(
        animal_farmer_points(
            Farm::new(),
            &[CardId::AnimalYard, CardId::ForestPasture],
            vec![yard]
        ),
        1
    );
    let reserve = [
        farm::Animal::Sheep,
        farm::Animal::Boar,
        farm::Animal::Cattle,
    ]
    .into_iter()
    .map(|animal| farm::AnimalPlacement {
        pen: farm::AnimalPen::Card {
            card: CardId::WildlifeReserve,
        },
        animal,
        count: 1,
    })
    .collect();
    assert_eq!(
        animal_farmer_points(Farm::new(), &[CardId::WildlifeReserve], reserve),
        2
    );
    assert_eq!(
        animal_farmer_points(Farm::new(), &[CardId::ForestPasture], vec![]),
        0
    );
    let yard = farm::AnimalPlacement {
        pen: farm::AnimalPen::Card {
            card: CardId::AnimalYard,
        },
        animal: farm::Animal::Sheep,
        count: 2,
    };
    assert_eq!(
        animal_farmer_points(
            Farm::new(),
            &[CardId::AnimalYard, CardId::WildlifeReserve],
            vec![yard.clone()]
        ),
        1
    );
    let mut both_full = vec![yard];
    both_full.extend(
        [
            farm::Animal::Sheep,
            farm::Animal::Boar,
            farm::Animal::Cattle,
        ]
        .into_iter()
        .map(|animal| farm::AnimalPlacement {
            pen: farm::AnimalPen::Card {
                card: CardId::WildlifeReserve,
            },
            animal,
            count: 1,
        }),
    );
    assert_eq!(
        animal_farmer_points(
            Farm::new(),
            &[CardId::AnimalYard, CardId::WildlifeReserve],
            both_full
        ),
        3
    );
}

#[test]
fn g_scoring_grump_awards_all_tied_fewest_families_and_round_scaled_wood() {
    let grump = card(108028);
    let mut game = fixture([vec![grump], vec![], vec![], vec![], vec![]], &[(0, grump)]);
    for (player, family) in game.state.players.iter_mut().zip([3, 2, 4, 2, 5]) {
        player.workers = vec![None; family];
    }
    let scores: Vec<_> = game
        .calculate_outcome()
        .scores
        .iter()
        .map(|score| score.cards)
        .collect();
    assert_eq!(scores, vec![0, 2, 0, 2, 0]);
    game.state.players[1].guest_workers.push(GuestWorker {
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        use_decision: worker_availability::GuestUseDecision::Accepted,
        round: 1,
        space: None,
    });
    game.state.players[3].reed_hut_resident = Some(ReedHutResident {
        activation_event_id: 1,
        space: None,
    });
    let scores_with_nonfamily: Vec<_> = game
        .calculate_outcome()
        .scores
        .iter()
        .map(|s| s.cards)
        .collect();
    assert_eq!(scores_with_nonfamily, scores);
    for (round, expected) in [4, 4, 4, 4, 4, 3, 3, 3, 2, 2, 2, 1, 1, 0]
        .into_iter()
        .enumerate()
    {
        let received: u32 = cards::on_play(grump, (round + 1) as u8)
            .unwrap()
            .iter()
            .filter_map(|effect| match effect {
                cards::Effect::Receive { goods, .. } => goods.get(&Good::Wood).copied(),
                _ => None,
            })
            .sum();
        assert_eq!(received, expected, "round {}", round + 1);
    }
}

#[test]
fn g_scoring_grump_real_play_receives_wood_and_normal_deal_save_retry_undo_record() {
    let grump = card(108028);
    let mut game = fixture([vec![grump], vec![], vec![], vec![], vec![]], &[]);
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, grump);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 14);
    normal_card_resume_undo(grump);
}

fn normal_card_resume_undo(played: CardId) {
    let mut game = (0..128)
        .map(|seed| Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap())
        .find(|game| game.state.card_table.hand(0).unwrap().contains(&played))
        .expect("normal E/G deal contains requested G occupation");
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    select_card(&mut game, 0, played);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::CardBody)
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("normal-played-body", Command::Advance).unwrap();
    assert_eq!(
        game.apply("normal-played-body", Command::Advance).unwrap(),
        receipt
    );
    restored
        .apply("normal-played-body", Command::Advance)
        .unwrap();
    assert_eq!(game, restored);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_clay_starter_mandatory_paid_renovation_uses_no_building_resources() {
    let clay = card(108013);
    let mut game = fixture([vec![clay], vec![], vec![], vec![], vec![]], &[]);
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, clay);
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: farm::FarmPlan::Renovate { .. },
                    ..
                }
            )
        })
    });
    assert!(
        !game
            .legal_actions()
            .contains(&Command::FinishAction { player: 0 })
    );
    let renovate = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: farm::FarmPlan::Renovate {
                        route: farm::RenovationRoute::NextMaterial
                    },
                    ..
                }
            )
        })
        .unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("clay-start-renovate", renovate.clone()).unwrap();
    assert_eq!(
        game.apply("clay-start-renovate", renovate.clone()).unwrap(),
        receipt
    );
    restored.apply("clay-start-renovate", renovate).unwrap();
    assert_eq!(game, restored);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].farm.material(),
        farm::HouseMaterial::Clay
    );
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn g_clay_starter_does_not_charge_or_renovate_ineligible_houses() {
    let clay = card(108013);
    for wooden_three in [true, false] {
        let mut game = fixture([vec![clay], vec![], vec![], vec![], vec![]], &[]);
        game.state.players[0].farm = if wooden_three {
            Farm::new()
                .plan(farm::FarmPlan::Build {
                    rooms: vec![Farm::new().legal_room_cells()[0]],
                    stables: vec![],
                })
                .unwrap()
                .0
        } else {
            Farm::new()
                .plan(farm::FarmPlan::Renovate {
                    route: farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0
        };
        let before = game.state.players[0].farm.clone();
        place(&mut game, 0, "occupation");
        select_card(&mut game, 0, clay);
        until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm, before);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 10);
    }
}

#[test]
fn g_clay_starter_reserves_mandatory_food_before_accepting_card_play() {
    let clay = card(108013);
    let mut game = fixture(
        [
            vec![clay, CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[],
    );
    game.state.players[0].inventory.clear();
    place(&mut game, 0, "occupation");
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let play = Command::ChooseCard {
        player: 0,
        card: clay,
        cost: CostChoice::Resources,
    };
    assert!(!game.legal_actions().contains(&play));
    let before = game.clone();
    assert!(game.apply("unfunded-clay-starter", play).is_err());
    assert_eq!(game, before);
    for contextual_food in [0, 1] {
        let required = 2 + contextual_food;
        for available in [required - 1, required] {
            let result = game.state.card_table.prepare_play_with_conditions_and_cost(
                0,
                clay,
                &goods(&[(Good::Food, available)]),
                CostChoice::Resources,
                game.card_play_conditions(0, Some(1)),
                goods(&[(Good::Food, contextual_food)]),
                game.state.round,
            );
            if available < required {
                assert!(result.is_err());
            } else {
                assert_eq!(
                    result.unwrap().quote().pay,
                    goods(&[(Good::Food, 1 + contextual_food)])
                );
            }
        }
    }
}

#[test]
fn g_clay_starter_normal_e_g_deal_save_retry_undo_and_public_record() {
    normal_card_resume_undo(card(108013));
}

#[test]
fn g_clay_starter_immediate_renovation_requires_live_original_activation() {
    let clay = card(108013);
    let mut game = fixture([vec![clay], vec![], vec![], vec![], vec![]], &[]);
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, clay);
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: farm::FarmPlan::Renovate { .. },
                    ..
                }
            )
        })
    });
    let renovate = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: farm::FarmPlan::Renovate { .. },
                    ..
                }
            )
        })
        .unwrap();
    let source = game.state.card_table.physical_rule_source(0, clay).unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, clay, source.activation_event_id, 999)
        .unwrap();
    assert!(!game.legal_actions().contains(&renovate));
    let before = game.clone();
    assert!(game.apply("stale-clay-renovation", renovate).is_err());
    assert_eq!(game, before);
}

#[test]
fn g_clay_starter_renovation_triggers_maid_and_weekend_worker() {
    let clay_starter = card(108013);
    let mut game = fixture(
        [
            vec![clay_starter, CardId::Maid, CardId::WeekendWorker],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Maid), (0, CardId::WeekendWorker)],
    );
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, clay_starter);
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
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WeekendWorker)
        })
    });
    assert_eq!(
        game.state.players[0].farm.material(),
        farm::HouseMaterial::Clay
    );
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::WeekendWorker)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
        }) && game.state.lifecycle.is_empty()
    });
    let build = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![game.state.players[0].farm.legal_room_cells()[0]],
            stables: vec![],
        },
        room_costs: vec![cards::RoomCostChoice::Ordinary],
        renovation_cost: None,
        wood_carver: None,
        decline_hedge_keeper: false,
    };
    assert!(game.legal_actions().contains(&build));
    apply(&mut game, build);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(
        game.state.players[0].farm.material(),
        farm::HouseMaterial::Clay
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], 8);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 9);
    assert_eq!(game.state.players[0].inventory[&Good::Clay], 8);
    assert_eq!(game.state.players[0].inventory[&Good::Reed], 9);
    let maid_reservations: Vec<_> = game
        .state
        .card_table
        .reservations()
        .filter(|reservation| reservation.source == CardId::Maid)
        .collect();
    assert_eq!(maid_reservations.len(), 13);
    assert!(maid_reservations.iter().all(|reservation| {
        reservation.owner == 0 && reservation.goods == goods(&[(Good::Food, 1)])
    }));
}

fn enter_g_harvest(game: &mut Game, round: u8) {
    game.state.round = round;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    game.state.lifecycle.clear();
    until(game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
}

#[test]
fn g_harvest_conversion_glass_recipes_require_oven_share_limit_and_keep_occupation_source() {
    let glass = card(108022);
    let artisan = card(108006);
    for (recipe_index, clay, food) in [(0, 1, 3), (1, 2, 5)] {
        let mut game = fixture(
            [vec![glass, artisan], vec![], vec![], vec![], vec![]],
            &[(0, glass), (0, artisan), (0, CardId::ClayOven)],
        );
        enter_g_harvest(&mut game, 4);
        let before = game.state.players[0].inventory.clone();
        let command = Command::ConvertCard {
            player: 0,
            card: glass,
            recipe_index,
            units: 1,
        };
        assert!(game.legal_actions().contains(&command));
        let before_double = game.clone();
        assert!(
            game.apply(
                "double-glass-recipe",
                Command::ConvertCard {
                    player: 0,
                    card: glass,
                    recipe_index,
                    units: 2,
                }
            )
            .is_err()
        );
        assert_eq!(game, before_double);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let receipt = game.apply("glass-convert", command.clone()).unwrap();
        assert_eq!(
            game.apply("glass-convert", command.clone()).unwrap(),
            receipt
        );
        restored.apply("glass-convert", command).unwrap();
        assert_eq!(game, restored);
        until(&mut game, |game| game.feeding_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            before[&Good::Food] + food
        );
        assert_eq!(
            game.state.players[0].inventory[&Good::Clay],
            before[&Good::Clay] - clay
        );
        let again = Command::ConvertCard {
            player: 0,
            card: glass,
            recipe_index: 1 - recipe_index,
            units: 1,
        };
        let before = game.clone();
        assert!(game.apply("second-glass-recipe", again).is_err());
        assert_eq!(game, before);
        assert!(game.state.source_ability_uses.is_empty());
        assert_eq!(
            Some(game.state.conversion_usage[0].opportunity_id),
            game.state.round_context.harvest_id
        );
    }
    let mut game = fixture([vec![glass], vec![], vec![], vec![], vec![]], &[(0, glass)]);
    enter_g_harvest(&mut game, 4);
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ConvertCard { card, .. } if *card == glass))
    );
}

#[test]
fn g_harvest_conversion_artisan_major_resource_once_per_actual_full_harvest() {
    let artisan = card(108006);
    let mut game = fixture(
        [vec![artisan], vec![], vec![], vec![], vec![]],
        &[(0, artisan), (0, CardId::Joinery), (0, CardId::Pottery)],
    );
    enter_g_harvest(&mut game, 4);
    for (conversion, expected) in [(CardId::Joinery, 4), (CardId::Pottery, 2)] {
        let before = game.state.players[0].inventory[&Good::Food];
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: conversion,
                recipe_index: 0,
                units: 1,
            },
        );
        until(&mut game, |game| game.feeding_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            before + expected
        );
    }
    let first = game.state.round_context.harvest_id;
    enter_g_harvest(&mut game, 7);
    assert_ne!(game.state.round_context.harvest_id, first);
    let before = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Joinery,
            recipe_index: 0,
            units: 1,
        },
    );
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(game.state.players[0].inventory[&Good::Food], before + 4);
}

#[test]
fn g_harvest_conversion_normal_e_g_deal_save_retry_undo_and_public_record() {
    normal_card_resume_undo(card(108006));
    normal_card_resume_undo(card(108022));
}

#[test]
fn g_harvest_conversion_artisan_requires_one_improvement_resource_food_contribution() {
    let empty = Inventory::new();
    let all_input = goods(&[(Good::Wood, 1), (Good::Grain, 1)]);
    let all_output = goods(&[(Good::Food, 4)]);
    let contribution = |card, good, food| ConversionContribution {
        deferred_output: Inventory::new(),
        source: crate::mooch::ConversionSource::Owned {
            source: crate::occupation_sources::RuleSource::Physical {
                source: crate::occupation_sources::PhysicalRuleSource {
                    card,
                    owner: 0,
                    activation_event_id: 1,
                },
            },
        },
        bonus_points: 0,
        card,
        recipe_index: 0,
        units: 1,
        opportunity_id: Some(77),
        input: goods(&[(good, 1)]),
        output: goods(&[(Good::Food, food)]),
    };
    for (contributions, expected) in [
        (vec![contribution(CardId::Joinery, Good::Wood, 2)], true),
        (
            vec![contribution(CardId::Cabinetmaker, Good::Wood, 2)],
            false,
        ),
        (vec![contribution(CardId::Windmill, Good::Grain, 2)], false),
        (
            vec![
                contribution(CardId::Cabinetmaker, Good::Wood, 2),
                contribution(CardId::Windmill, Good::Grain, 2),
            ],
            false,
        ),
        (
            vec![
                contribution(CardId::Joinery, Good::Wood, 0),
                contribution(CardId::Windmill, Good::Grain, 2),
            ],
            false,
        ),
    ] {
        let mut context = cards::TriggerContext {
            target: cards::Target::GoodsConvert,
            boundary: Boundary::After,
            actor_is_owner: true,
            owner_inventory: &empty,
            owner_farm: cards::FarmFacts::default(),
            action_space: None,
            current_round_action_space: None,
            card_facts: cards::TriggerFacts {
                full_harvest_event_id: Some(77),
                conversion_harvest_event_id: Some(77),
                conversion_contributions: &contributions,
                ..Default::default()
            },
            played_card: None,
            conversion_source_card: None,
            cause_is_action: false,
            taken: &empty,
            taken_from_action_space: &empty,
            retained_from_action_space: None,
            actual_conversion_input: &all_input,
            actual_conversion_output: &all_output,
            farm_change: Default::default(),
            family_counts: Default::default(),
            completed_action_branches: &[],
            take_requested_goods: &[],
            round: 4,
        };
        assert_eq!(
            cards::trigger_effect(card(108006), 0, &context)
                .unwrap()
                .is_some(),
            expected
        );
        context.card_facts.source_used_this_full_harvest = true;
        assert!(
            cards::trigger_effect(card(108006), 0, &context)
                .unwrap()
                .is_none()
        );
        context.card_facts.source_used_this_full_harvest = false;
        context.card_facts.full_harvest_event_id = None;
        context.card_facts.conversion_harvest_event_id = None;
        assert!(
            cards::trigger_effect(card(108006), 0, &context)
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn g_harvest_conversion_borrowed_artisan_uses_independent_real_receipts_and_scope() {
    let artisan = card(108006);
    let mut game = fixture(
        [
            vec![CardId::JackOfAllTrades],
            vec![],
            vec![artisan],
            vec![],
            vec![],
        ],
        &[
            (0, CardId::JackOfAllTrades),
            (0, CardId::Joinery),
            (0, CardId::Pottery),
            (2, artisan),
            (2, CardId::BasketmakersWorkshop),
        ],
    );
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    game.state.lifecycle.clear();
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "harvest-feeding"
                && timing.boundary == Boundary::Before
                && timing.player == 0
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: artisan,
            },
        },
    );
    until(&mut game, |game| {
        game.state.card_table.rule_source(0, artisan).is_some()
    });
    assert!(!game.state.lifecycle_trace.iter().any(|event| {
        event.operation.target == "harvest-feeding" && event.boundary == Some(Boundary::Start)
    }));
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        event.operation.target == "harvest-feeding" && event.boundary == Some(Boundary::Start)
    }));
    let borrowed = game.state.card_table.rule_source(0, artisan).unwrap();
    assert_ne!(
        borrowed.use_key(),
        game.state
            .card_table
            .rule_source(2, artisan)
            .unwrap()
            .use_key()
    );
    for (conversion, expected) in [(CardId::Joinery, 4), (CardId::Pottery, 2)] {
        let before = game.state.players[0].inventory[&Good::Food];
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: conversion,
                recipe_index: 0,
                units: 1,
            },
        );
        until(&mut game, |game| game.feeding_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            before + expected
        );
    }
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(game, restored);
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 2)
    });
    assert!(game.state.card_table.rule_source_live(borrowed));
    let before = game.state.players[2].inventory[&Good::Food];
    apply(
        &mut game,
        Command::ConvertCard {
            player: 2,
            card: CardId::BasketmakersWorkshop,
            recipe_index: 0,
            units: 1,
        },
    );
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(game.state.players[2].inventory[&Good::Food], before + 5);
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert!(!game.state.card_table.rule_source_live(borrowed));
}

#[test]
fn g_harvest_conversion_jack_phase_borrowing_precedes_start_events() {
    let mut game = fixture([vec![], vec![], vec![], vec![], vec![]], &[]);
    enter_g_harvest(&mut game, 4);
    until(&mut game, |game| game.state.phase == Phase::RoundEnd);
    let jack = cards::card(CardId::JackOfAllTrades).unwrap();
    for (index, target) in [
        (4, "harvest-field"),
        (5, "harvest-feeding"),
        (6, "harvest-breeding"),
    ] {
        let before = game
            .state
            .lifecycle_trace
            .iter()
            .position(|event| {
                event.operation.target == target && event.boundary == Some(Boundary::Before)
            })
            .expect("phase Before event");
        let start = game
            .state
            .lifecycle_trace
            .iter()
            .position(|event| {
                event.operation.target == target && event.boundary == Some(Boundary::Start)
            })
            .expect("phase Start event");
        assert!(before < start, "{target} Before must precede Start");
        assert_eq!(
            game.state.lifecycle_trace[before].operation,
            game.state.lifecycle_trace[start].operation
        );
        assert_eq!(jack.abilities[index].trigger.boundary, Boundary::Before);
        assert_eq!(
            jack.abilities[index].trigger.target,
            match index {
                4 => cards::Target::HarvestField,
                5 => cards::Target::HarvestFeeding,
                6 => cards::Target::HarvestBreeding,
                _ => unreachable!(),
            }
        );
    }
}

#[test]
fn g_harvest_conversion_glass_uses_the_canonical_oven_classification() {
    let stock = goods(&[(Good::Clay, 2)]);
    for (oven, expected) in [
        (CardId::ClayOven, true),
        (CardId::StoneOven, true),
        (CardId::WoodFiredOven, true),
        (CardId::BakersOven, true),
        (CardId::ErrantOven, true),
        (CardId::BakersKitchen, false),
        (CardId::Bakehouse, false),
        (CardId::Fireplace2, false),
        (CardId::CookingHearth4, false),
    ] {
        let context = cards::ConversionContext {
            inventory: &stock,
            owner_cards: &[oven],
            cards_in_play: &[oven],
            target: cards::Target::Harvest,
            boundary: Boundary::During,
            breeding: false,
            birth_settlement: false,
            forbid_animal_to_food: false,
            vegetable_food_reduction: 0,
            used_input: 0,
        };
        assert_eq!(
            cards::quote_conversion(card(108022), 0, 1, &context).is_ok(),
            expected,
            "oven={oven}"
        );
    }
}

#[test]
fn g_glutton_final_normal_feed_then_three_food_per_point_up_to_six() {
    let glutton = card(108023);
    let mut game = fixture(
        [vec![glutton], vec![], vec![], vec![], vec![]],
        &[(0, glutton)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 25)]);
    enter_g_harvest(&mut game, 14);
    assert!(!game.timing_observation().is_some_and(|timing| {
        timing
            .choices
            .iter()
            .any(|choice| choice.source_card == glutton)
    }));
    let required = game.feeding_observation().unwrap().required;
    assert_eq!(required, 4);
    apply(
        &mut game,
        Command::Feed {
            player: 0,
            food: required,
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == glutton)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "family-feed");
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == glutton)
        .unwrap()
        .key;
    for amount in [1, 17, 21] {
        let before = game.clone();
        assert!(
            game.apply(
                &format!("bad-glutton-{amount}"),
                Command::ChooseEffectOption {
                    player: 0,
                    key,
                    option: rule_actions::EffectOption::PayThenReceive {
                        cost: goods(&[(Good::Food, amount)]),
                        goods: Inventory::new(),
                    },
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 18)]),
            goods: Inventory::new(),
        },
    };
    assert!(game.legal_actions().contains(&command));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("glutton-six-points", command.clone()).unwrap();
    assert_eq!(
        game.apply("glutton-six-points", command.clone()).unwrap(),
        receipt
    );
    restored.apply("glutton-six-points", command).unwrap();
    assert_eq!(game, restored);
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
    });
    assert_eq!(
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        6
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 3)]));
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(&event.result,
        Some(rounds::LifecycleResult::AbilityConversion { source, input, output, bonus_points: 6, .. })
            if source.card() == glutton && input == &goods(&[(Good::Food, 18)]) && output.is_empty()))
    );
}

#[test]
fn g_glutton_requires_final_normal_feed_and_available_surplus() {
    let glutton = card(108023);
    for (round, food, paid) in [(7, 22, 4), (14, 10, 0), (14, 6, 4)] {
        let mut game = fixture(
            [vec![glutton], vec![], vec![], vec![], vec![]],
            &[(0, glutton)],
        );
        game.state.players[0].inventory = goods(&[(Good::Food, food)]);
        enter_g_harvest(&mut game, round);
        apply(
            &mut game,
            Command::Feed {
                player: 0,
                food: paid,
            },
        );
        until(&mut game, |game| {
            game.feeding_observation()
                .is_some_and(|feeding| feeding.player == 1)
        });
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0
            ),
            0
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], food - paid);
    }
}

#[test]
fn g_glutton_normal_e_g_deal_save_retry_undo_and_public_record() {
    normal_card_resume_undo(card(108023));
}

#[test]
fn g_glutton_seventeen_surplus_food_limits_choice_to_five_points() {
    let glutton = card(108023);
    let mut game = fixture(
        [vec![glutton], vec![], vec![], vec![], vec![]],
        &[(0, glutton)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 21)]);
    enter_g_harvest(&mut game, 14);
    apply(&mut game, Command::Feed { player: 0, food: 4 });
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == glutton)
        })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == glutton)
        .unwrap();
    assert_eq!(
        choice.effect,
        rule_actions::TimingEffect::PayForPoints {
            good: Good::Food,
            cost_per_point: std::num::NonZeroU32::new(3).unwrap(),
            maximum: 5,
        }
    );
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: rule_actions::EffectOption::PayThenReceive {
                cost: goods(&[(Good::Food, 15)]),
                goods: Inventory::new(),
            },
        },
    );
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
    assert_eq!(
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        5
    );
}

#[test]
fn g_freeloader_first_actual_placement_allows_occupied_space_then_expires() {
    let freeloader = card(108020);
    let mut game = fixture(
        [vec![freeloader], vec![], vec![], vec![], vec![]],
        &[(0, freeloader)],
    );
    place(&mut game, 1, "forest");
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let source = game.state.card_table.rule_source(0, freeloader).unwrap();
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "forest")
        .unwrap()
        .accumulation = goods(&[(Good::Wood, 2)]);
    assert_eq!(
        game.placement_permission(0, WorkerRef::Family { index: 1 }, "forest")
            .unwrap(),
        Some(stored_goods::PlacementPermission::SourceAccess(source))
    );
    game.state.current_player = Some(0);
    let command = Command::Place {
        player: 0,
        worker: 1,
        space: "forest".into(),
    };
    assert!(game.legal_actions().contains(&command));
    let before = game.clone();
    let receipt = game.apply("freeloader-first", command.clone()).unwrap();
    let mut restored: Game =
        serde_json::from_value(serde_json::to_value(&before).unwrap()).unwrap();
    restored.apply("freeloader-first", command.clone()).unwrap();
    assert_eq!(game.apply("freeloader-first", command).unwrap(), receipt);
    assert_eq!(restored, game);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    place(&mut game, 2, "day_laborer");
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(matches!(
        game.placement_permission(0, WorkerRef::Family { index: 0 }, "day_laborer"),
        Err(RuleError::OccupiedSpace(_))
    ));
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 12);
    assert!(
        game.placement_permission(0, WorkerRef::Family { index: 0 }, "starting_player")
            .is_ok()
    );
}

#[test]
fn g_freeloader_first_starting_player_and_empty_accumulation_are_forbidden() {
    let freeloader = card(108020);
    let mut game = fixture(
        [vec![freeloader], vec![], vec![], vec![], vec![]],
        &[(0, freeloader)],
    );
    for occupied in [false, true] {
        if occupied {
            game.state.players[1].workers[0] = Some("starting_player".into());
        }
        let command = Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        };
        assert!(!game.legal_actions().contains(&command));
        let before = game.clone();
        assert!(
            game.apply(&format!("freeloader-start-{occupied}"), command)
                .is_err()
        );
        assert_eq!(game, before);
    }
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "forest")
        .unwrap()
        .accumulation
        .clear();
    let command = Command::Place {
        player: 0,
        worker: 0,
        space: "forest".into(),
    };
    assert!(!game.legal_actions().contains(&command));
    assert!(game.apply("freeloader-empty", command).is_err());
    let direct = game
        .state
        .spaces
        .iter_mut()
        .find(|space| space.id == "p5_reed_stone_wood")
        .unwrap();
    direct.accumulation.clear();
    assert!(!direct.immediate.is_empty());
    game.state.players[1].workers[1] = Some("p5_reed_stone_wood".into());
    let command = Command::Place {
        player: 0,
        worker: 0,
        space: "p5_reed_stone_wood".into(),
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 11);
    assert_eq!(game.state.players[0].inventory[&Good::Stone], 11);
}

#[test]
fn g_freeloader_permission_rechecks_live_activation_before_actual_body() {
    let freeloader = card(108020);
    let mut game = fixture(
        [vec![freeloader], vec![], vec![], vec![], vec![]],
        &[(0, freeloader)],
    );
    game.state.players[1].workers[0] = Some("day_laborer".into());
    place(&mut game, 0, "day_laborer");
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::WorkerPlaceBody)
    });
    let source = game.state.card_table.rule_source(0, freeloader).unwrap();
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, freeloader, source.activation_event_id(), cause)
        .unwrap();
    let before = game.clone();
    assert!(
        game.apply("freeloader-inactive-body", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn g_freeloader_normal_e_g_deal_save_retry_undo_and_public_record() {
    normal_card_resume_undo(card(108020));
}

#[test]
fn g_freeloader_actual_guest_creation_and_first_guest_consume_round_permission() {
    let freeloader = card(108020);
    let mut game = fixture(
        [
            vec![freeloader, CardId::Guest],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[],
    );
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, freeloader);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    game.state.current_player = Some(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    select_card(&mut game, 0, CardId::Guest);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert_eq!(game.state.players[0].guest_workers[0].round, 2);
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(&mut game, |game| {
        game.state.round == 2 && game.state.phase == Phase::Work && game.state.lifecycle.is_empty()
    });
    place(&mut game, 1, "day_laborer");
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    game.state.current_player = Some(0);
    let guest = Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "day_laborer".into(),
    };
    assert!(game.legal_actions().contains(&guest));
    apply(&mut game, guest);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(matches!(
        game.placement_permission(0, WorkerRef::Family { index: 0 }, "day_laborer"),
        Err(RuleError::OccupiedSpace(_))
    ));
    game.state.players[2].workers[0] = Some("plow_field".into());
    assert!(matches!(
        game.placement_permission(0, WorkerRef::Family { index: 0 }, "plow_field"),
        Err(RuleError::OccupiedSpace(_))
    ));
    assert!(
        game.placement_permission(0, WorkerRef::Family { index: 0 }, "starting_player")
            .is_ok()
    );
}

#[test]
fn g_astronomer_printed_food_and_end_work_points_are_source_bound() {
    let astronomer = card(108007);
    assert_eq!(
        cards::on_play(astronomer, 1).unwrap(),
        vec![cards::Effect::Receive {
            source: astronomer,
            goods: goods(&[(Good::Food, 2)])
        }]
    );
    let mut game = fixture(
        [vec![astronomer], vec![], vec![], vec![], vec![]],
        &[(0, astronomer)],
    );
    game.state.players[0].workers = [
        "build_rooms_or_stables",
        "starting_player",
        "grain_seeds",
        "plow_field",
        "occupation",
    ]
    .iter()
    .map(|space| Some((*space).into()))
    .collect();
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == astronomer)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "work-phase");
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == astronomer)
        .unwrap()
        .key;
    // Frozen final locations remain valid throughout the award continuation.
    game.state.players[0].workers.fill(Some("fishing".into()));
    let command = Command::ChooseEffect { player: 0, key };
    assert!(game.legal_actions().contains(&command));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("astronomer-line", command.clone()).unwrap();
    restored.apply("astronomer-line", command.clone()).unwrap();
    assert_eq!(game.apply("astronomer-line", command).unwrap(), receipt);
    assert_eq!(game, restored);
    until(&mut game, |game| {
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0)
            == 5
    });
    let bodies = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| event.operation.target == "bonus-points" && event.boundary.is_none())
        .collect::<Vec<_>>();
    assert_eq!(bodies.len(), 1);
    assert_eq!(
        serde_json::to_value(&bodies[0].result).unwrap()["bonus_points"],
        5
    );
}

#[test]
fn g_astronomer_actual_end_work_recognizes_distinct_equal_size_global_lines() {
    let astronomer = card(108007);
    let cases: &[(&[&str], i64)] = &[
        (
            &["build_rooms_or_stables", "starting_player", "grain_seeds"],
            1,
        ),
        (
            &[
                "build_rooms_or_stables",
                "starting_player",
                "grain_seeds",
                "plow_field",
            ],
            3,
        ),
        (&["forest", "clay_pit", "reed_bank"], 1),
        (&["forest", "clay_pit", "reed_bank", "fishing"], 3),
        (
            &[
                "build_rooms_or_stables",
                "starting_player",
                "grain_seeds",
                "forest",
                "clay_pit",
                "reed_bank",
            ],
            2,
        ),
        (&["round2", "round3", "round4", "round6", "round9"], 1),
        (&["round1", "forest", "clay_pit"], 0),
        (&["round1", "round2", "round5", "round8", "round10"], 5),
        (&["round8", "round10", "round12", "round14"], 3),
        (&["forest", "clay_pit", "clay_pit"], 0),
        (&["forest", "clay_pit", "master_forester"], 0),
    ];
    for &(spaces, expected) in cases {
        let mut game = fixture(
            [vec![astronomer], vec![], vec![], vec![], vec![]],
            &[(0, astronomer)],
        );
        game.state.round = 14;
        game.state.players[0].workers = spaces
            .iter()
            .map(|space| {
                let space = space
                    .strip_prefix("round")
                    .and_then(|round| round.parse::<usize>().ok())
                    .map(|round| game.round_order[round - 1].as_str())
                    .unwrap_or(space);
                Some(space.into())
            })
            .collect();
        if spaces.len() == 6 {
            let player = &mut game.state.players[0];
            player.guest_workers.push(GuestWorker {
                timing: worker_availability::GuestPlacementTiming::Ordinary,
                use_decision: worker_availability::GuestUseDecision::Accepted,
                round: game.state.round,
                space: player.workers.pop().unwrap(),
            });
        }
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        if expected > 0 {
            until(&mut game, |game| game.timing_observation().is_some());
            let legacy = RulesRevision::V3.check_reconstructed_state(&mut game);
            assert_eq!(
                legacy,
                if expected == 2 {
                    Err(RuleError::IncompatibleLegacyCardRuling(astronomer))
                } else {
                    Ok(())
                },
                "{spaces:?}"
            );
        }
        until(&mut game, |game| game.feeding_observation().is_some());
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0
            ),
            expected,
            "{spaces:?}"
        );
    }
}

#[test]
fn g_astronomer_green_layout_is_shared_fixed_geometry_and_duplicate_spaces_do_not_count() {
    let rounds = (1..=14)
        .map(|round| format!("r{round}"))
        .collect::<Vec<_>>();
    let green = [
        "p5_take_animals",
        "p5_wood_4",
        "p5_clay_3",
        "p5_reed_stone_wood",
        "p5_occupation_or_family_growth",
        "p5_build_room_or_traveling_players",
    ]
    .map(str::to_owned);
    let spaces = [green[0].clone(), green[2].clone(), green[4].clone()];
    assert_eq!(
        board_layout::equal_size_line_points(&spaces, &rounds, Some(&green)),
        1
    );
    assert_eq!(
        board_layout::equal_size_line_points(
            &[green[0].clone(), green[0].clone(), green[2].clone()],
            &rounds,
            Some(&green)
        ),
        0
    );
    assert_eq!(
        board_layout::equal_size_line_points(
            &[
                green[0].clone(),
                green[1].clone(),
                "build_rooms_or_stables".into()
            ],
            &rounds,
            Some(&green)
        ),
        0
    );
}

#[test]
fn g_astronomer_actual_last_action_borrow_awards_points_without_on_play_food() {
    let astronomer = card(108007);
    let jack = CardId::JackOfAllTrades;
    let mut game = fixture(
        [vec![jack], vec![], vec![astronomer], vec![], vec![]],
        &[(0, jack), (2, astronomer)],
    );
    game.state.players[0].workers = vec![None, Some("clay_pit".into()), Some("reed_bank".into())];
    for player in game.state.players.iter_mut().skip(1) {
        player.workers.fill(Some("occupation".into()));
    }
    place(&mut game, 0, "forest");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "action-use"
                && timing.boundary == Boundary::End
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == jack)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == jack)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: astronomer,
            },
        },
    );
    until(&mut game, |game| {
        game.state.card_table.rule_source(0, astronomer).is_some()
    });
    let source = game.state.card_table.rule_source(0, astronomer).unwrap();
    assert!(matches!(
        source,
        occupation_sources::RuleSource::Borrowed { .. }
    ));
    until(&mut game, |game| {
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0)
            == 1
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 9);
    assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(&event.result, Some(rounds::LifecycleResult::AbilityPoints { source: actual, bonus_points: 1 }) if actual.source == source)));
    until(&mut game, |game| {
        !game.state.card_table.rule_source_live(source)
    });
    assert_eq!(
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        1
    );
}

#[test]
fn g_astronomer_and_waltzer_actual_plays_reuse_one_saved_layout_and_random_draw() {
    let astronomer = card(108007);
    let mut game = fixture(
        [
            vec![astronomer, CardId::Waltzer],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[],
    );
    place(&mut game, 0, "occupation");
    select_card(&mut game, 0, astronomer);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let layout = game.green_action_layout().unwrap().clone();
    let random = game.state.card_random;
    assert_eq!(game.state.players[0].inventory[&Good::Food], 12);
    game.state.current_player = Some(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    select_card(&mut game, 0, CardId::Waltzer);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.green_action_layout(), Some(&layout));
    assert_eq!(game.state.card_random, random);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::BoardActionLayout { .. })
                ))
            .count(),
        1
    );
}

#[test]
fn g_food_critic_printed_definition() {
    let critic = card(108019);
    let definition = cards::card(critic).expect("complete Food Critic");
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(critic).min_players, Some(1));
    assert_eq!(definition.abilities.len(), 10);
}

fn critic_markers(game: &Game, owner: usize) -> BTreeSet<Good> {
    let source = game.state.card_table.rule_source(owner, card(108019));
    game.state
        .card_animal_states
        .iter()
        .find(|state| Some(state.source) == source)
        .map(|state| match &state.holding {
            crate::card_animals::CardAnimalHolding::DistinctMarkers { goods } => goods.clone(),
            _ => panic!("Food Critic marker type"),
        })
        .unwrap_or_default()
}
fn select_critic_marker(game: &mut Game, good: Good) {
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.choices.iter().any(|choice| {
                choice.source_card == card(108019)
                    && choice.effect == rule_actions::TimingEffect::StoreDistinctMarker { good }
            })
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| {
            choice.source_card == card(108019)
                && choice.effect == rule_actions::TimingEffect::StoreDistinctMarker { good }
        })
        .unwrap()
        .key;
    apply(
        game,
        Command::ChooseEffect {
            player: timing.player,
            key,
        },
    );
}

#[test]
fn g_food_critic_normal_fishing_marker_survives_save_and_replay_and_undo() {
    let critic = card(108019);
    let mut game = Game::with_decks(10, 0, vec![Deck::E, Deck::G]).unwrap();
    assert!(game.state.card_table.hand(0).unwrap().contains(&critic));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    select_card(&mut game, 0, critic);
    for _ in 0..700 {
        if game.state.current_player == Some(0) && settled(&game) {
            break;
        }
        let other_placement = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::Place { space, .. } if space != "fishing"));
        if let Some(command) = other_placement {
            apply(&mut game, command);
        } else {
            progress(&mut game);
        }
    }
    assert_eq!(game.state.current_player, Some(0));
    assert!(settled(&game));
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "fishing".into(),
        },
    );
    until(&mut game, |game| offered(game, critic));
    let command = Command::ChooseEffect {
        player: 0,
        key: effect_key(&game, critic),
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("normal-critic-food", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-critic-food", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("normal-critic-food", command).unwrap(),
        receipt
    );
    until(&mut game, settled);
    until(&mut restored, settled);
    assert_eq!(game, restored);
    assert_eq!(critic_markers(&game, 0), BTreeSet::from([Good::Food]));
    assert_replay(&game);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert!(critic_markers(&game, 0).is_empty());
}

#[test]
fn g_food_critic_fishing_and_bread_count_but_raw_grain_and_brewing_do_not() {
    let critic = card(108019);
    let mut game = fixture(
        [
            vec![critic, CardId::Brewery],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, critic)],
    );
    game.state.players[0].inventory.insert(Good::Grain, 2);
    let brewery = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::Brewery,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(brewery, activation)
        .unwrap();
    apply(
        &mut game,
        Command::ConvertRaw {
            player: 0,
            good: Good::Grain,
            amount: 1,
        },
    );
    for _ in 0..100 {
        assert!(!offered(&game, critic), "raw grain is not bread");
        if game.state.lifecycle.is_empty() {
            break;
        }
        progress(&mut game);
    }
    assert!(game.state.lifecycle.is_empty());
    assert!(critic_markers(&game, 0).is_empty());
    enter_g_harvest(&mut game, 4);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Brewery,
            recipe_index: 0,
            units: 1,
        },
    );
    for _ in 0..100 {
        assert!(!offered(&game, critic), "brewing is not bread");
        if game.feeding_observation().is_some() {
            break;
        }
        progress(&mut game);
    }
    assert!(game.feeding_observation().is_some());
    assert!(critic_markers(&game, 0).is_empty());

    let mut fishing = fixture(
        [vec![critic], vec![], vec![], vec![], vec![]],
        &[(0, critic)],
    );
    let food = fishing.state.players[0].inventory[&Good::Food];
    place(&mut fishing, 0, "fishing");
    until(&mut fishing, settled);
    assert_eq!(critic_markers(&fishing, 0), BTreeSet::from([Good::Food]));
    assert_eq!(fishing.state.players[0].inventory[&Good::Food], food + 1);

    let mut baking = fixture(
        [
            vec![critic, CardId::SimpleFireplace],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, critic), (0, CardId::SimpleFireplace)],
    );
    baking.state.players[0].inventory.insert(Good::Grain, 1);
    if !baking
        .state
        .spaces
        .iter()
        .any(|space| space.id == "sow_and_bake")
    {
        baking.state.spaces.push(round_space("sow_and_bake"));
    }
    place(&mut baking, 0, "sow_and_bake");
    until(&mut baking, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::BeginBake {
                    card: CardId::SimpleFireplace,
                    units: 1,
                    ..
                }
            )
        })
    });
    let bake = baking
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::BeginBake {
                    card: CardId::SimpleFireplace,
                    units: 1,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut baking, bake);
    until(&mut baking, |game| {
        game.baking_observation()
            .is_some_and(|bake| bake.baked_grain == 1)
    });
    apply(&mut baking, Command::FinishBake { player: 0 });
    select_critic_marker(&mut baking, Good::Grain);
    until(&mut baking, settled);
    assert_eq!(critic_markers(&baking, 0), BTreeSet::from([Good::Grain]));
    assert_eq!(baking.state.players[0].inventory.get(&Good::Grain), None);
    assert_eq!(baking.state.players[0].inventory[&Good::Food], 12);
}

#[test]
fn g_food_critic_actual_improvement_and_animal_conversions_use_consumed_inputs() {
    let critic = card(108019);
    let mut game = fixture(
        [
            vec![critic, CardId::Taxidermist],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[
            (0, critic),
            (0, CardId::Taxidermist),
            (0, CardId::Joinery),
            (0, CardId::Fireplace2),
        ],
    );
    enter_g_harvest(&mut game, 4);
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Joinery,
            recipe_index: 0,
            units: 1,
        },
    );
    select_critic_marker(&mut game, Good::Wood);
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 9);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    game.state.players[0].inventory.insert(Good::Sheep, 1);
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
    select_critic_marker(&mut game, Good::Sheep);
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(
        critic_markers(&game, 0),
        BTreeSet::from([Good::Wood, Good::Sheep])
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), None);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 4);
    assert_eq!(game.state.card_animal_states.len(), 1);
}

#[test]
fn g_food_critic_distinct_thresholds_are_outside_personal_inventory() {
    let critic = card(108019);
    let kinds = [
        Good::Food,
        Good::Grain,
        Good::Vegetable,
        Good::Sheep,
        Good::Boar,
        Good::Cattle,
        Good::Wood,
        Good::Clay,
        Good::Reed,
        Good::Stone,
    ];
    for (count, points) in [(0, 0), (3, 0), (4, 1), (5, 2), (6, 4), (7, 6), (10, 6)] {
        let mut game = fixture(
            [vec![critic], vec![], vec![], vec![], vec![]],
            &[(0, critic)],
        );
        let inventory = game.state.players[0].inventory.clone();
        let base = game.calculate_outcome().scores[0].cards;
        let source = game.state.card_table.rule_source(0, critic).unwrap();
        game.state
            .card_animal_states
            .push(crate::card_animals::CardAnimalState {
                source,
                holding: crate::card_animals::CardAnimalHolding::DistinctMarkers {
                    goods: kinds[..count].iter().copied().collect(),
                },
            });
        assert_eq!(game.calculate_outcome().scores[0].cards, base + points);
        assert_eq!(game.inventory_with_taxidermist(0), inventory);
        let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(game, restored);
    }
}

#[test]
fn g_food_critic_actual_borrowed_conversion_keeps_owner_markers_independent_and_expires() {
    let critic = card(108019);
    let mut game = fixture(
        [
            vec![CardId::JackOfAllTrades],
            vec![],
            vec![critic],
            vec![],
            vec![],
        ],
        &[
            (0, CardId::JackOfAllTrades),
            (0, CardId::Joinery),
            (2, critic),
            (2, CardId::Fireplace2),
        ],
    );
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "harvest-feeding"
                && timing.player == 0
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: critic,
            },
        },
    );
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    let borrowed = game.state.card_table.rule_source(0, critic).unwrap();
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Joinery,
            recipe_index: 0,
            units: 1,
        },
    );
    select_critic_marker(&mut game, Good::Wood);
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(critic_markers(&game, 0), BTreeSet::from([Good::Wood]));
    assert!(critic_markers(&game, 2).is_empty());
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(game, restored);
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 2)
    });
    game.state.players[2].inventory.insert(Good::Vegetable, 1);
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&Good::Vegetable))
        .unwrap();
    apply(
        &mut game,
        Command::ConvertCard {
            player: 2,
            card: CardId::Fireplace2,
            recipe_index,
            units: 1,
        },
    );
    select_critic_marker(&mut game, Good::Vegetable);
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(critic_markers(&game, 0), BTreeSet::from([Good::Wood]));
    assert_eq!(critic_markers(&game, 2), BTreeSet::from([Good::Vegetable]));
    until(&mut game, |game| {
        !game.state.card_table.rule_source_live(borrowed)
    });
    assert_eq!(game.state.card_animal_states.len(), 1);
    assert_eq!(critic_markers(&game, 2), BTreeSet::from([Good::Vegetable]));
}

#[test]
fn g_food_critic_records_only_input_of_the_same_food_producing_contribution() {
    let empty = Inventory::new();
    let input = goods(&[(Good::Wood, 1), (Good::Vegetable, 1)]);
    let output = goods(&[(Good::Food, 2)]);
    let contributions = [
        ConversionContribution {
            deferred_output: Inventory::new(),
            source: crate::mooch::ConversionSource::Owned {
                source: crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::Joinery,
                        owner: 0,
                        activation_event_id: 1,
                    },
                },
            },
            card: CardId::Joinery,
            recipe_index: 0,
            units: 1,
            opportunity_id: Some(7),
            bonus_points: 0,
            input: goods(&[(Good::Wood, 1)]),
            output: Inventory::new(),
        },
        ConversionContribution {
            deferred_output: Inventory::new(),
            card: CardId::Fireplace2,
            source: crate::mooch::ConversionSource::Owned {
                source: crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::Fireplace2,
                        owner: 0,
                        activation_event_id: 1,
                    },
                },
            },
            recipe_index: 0,
            units: 1,
            opportunity_id: Some(7),
            bonus_points: 0,
            input: goods(&[(Good::Vegetable, 1)]),
            output: output.clone(),
        },
    ];
    let context = cards::TriggerContext {
        target: cards::Target::GoodsConvert,
        boundary: Boundary::After,
        actor_is_owner: true,
        owner_inventory: &empty,
        owner_farm: cards::FarmFacts::default(),
        action_space: None,
        current_round_action_space: None,
        card_facts: cards::TriggerFacts {
            conversion_contributions: &contributions,
            ..Default::default()
        },
        played_card: None,
        conversion_source_card: None,
        cause_is_action: false,
        taken: &empty,
        taken_from_action_space: &empty,
        retained_from_action_space: None,
        actual_conversion_input: &input,
        actual_conversion_output: &output,
        farm_change: Default::default(),
        family_counts: Default::default(),
        completed_action_branches: &[],
        take_requested_goods: &[],
        round: 4,
    };
    let definition = cards::card(card(108019)).unwrap();
    for (good, expected) in [(Good::Wood, false), (Good::Vegetable, true)] {
        let index = definition
            .abilities
            .iter()
            .position(|ability| {
                matches!(ability.effect,
            cards::AbilityEffect::StoreDistinctMarker { good: candidate } if candidate == good)
            })
            .unwrap();
        assert_eq!(
            cards::trigger_effect(card(108019), index, &context)
                .unwrap()
                .is_some(),
            expected
        );
    }
}

#[test]
fn g_grain_lover_printed_round_limit_and_normal_play() {
    let lover = card(108027);
    let definition = cards::card(lover).expect("complete Grain Lover");
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(lover).min_players, Some(3));
    assert_eq!(cards::on_play(lover, 7).unwrap().len(), 1);
    assert!(cards::on_play(lover, 8).unwrap().is_empty());
    let mut game = (0..128)
        .map(|seed| Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap())
        .find(|game| game.state.card_table.hand(0).unwrap().contains(&lover))
        .expect("normal E/G deal contains Grain Lover");
    let before = game.state.clone();
    grain_lover_play(&mut game);
    let cell = farm::CellId::new(2, 0).unwrap();
    grain_lover_plow(&mut game, cell);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for game in [&mut game, &mut restored] {
        apply(game, Command::FinishAction { player: 0 });
        until(game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.fields(), vec![cell]);
    }
    assert_eq!(game, restored);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

fn choose_g_farm(game: &mut Game, plan: farm::FarmPlan) {
    apply(
        game,
        Command::ChooseFarm {
            player: 0,
            plan,
            room_costs: vec![],
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
}
fn grain_lover_play(game: &mut Game) {
    place(game, 0, "occupation");
    select_card(game, 0, card(108027));
    until(game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::ActionChoice
                && pending.granted_action == Some(cards::GrantedAction::PlowThenSowGrain)
        })
    });
}
fn grain_lover_plow(game: &mut Game, cell: farm::CellId) {
    choose_g_farm(
        game,
        farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        },
    );
    until(game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::ActionChoice
                && pending.granted_action == Some(cards::GrantedAction::SowGrainInNewField { cell })
        })
    });
}

#[test]
fn g_grain_lover_sows_own_grain_only_in_actual_new_field_with_normal_sow_effects() {
    let lover = card(108027);
    let mut game = fixture(
        [
            vec![lover, CardId::Smallholder],
            vec![CardId::FieldWorker],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Smallholder), (1, CardId::FieldWorker)],
    );
    let old = farm::CellId::new(2, 0).unwrap();
    let new = farm::CellId::new(3, 0).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![old],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory.insert(Good::Grain, 2);
    game.state.players[0].inventory.insert(Good::Vegetable, 1);
    grain_lover_play(&mut game);
    grain_lover_plow(&mut game, new);
    let sow = |cell: farm::CellId, crop| farm::FarmPlan::Sow {
        plantings: vec![farm::Planting {
            site: cell.into(),
            crop,
        }],
    };
    for invalid in [sow(old, farm::Crop::Grain), sow(new, farm::Crop::Vegetable)] {
        let command = Command::ChooseFarm {
            player: 0,
            plan: invalid,
            room_costs: vec![],
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        };
        assert!(!game.legal_actions().contains(&command));
        let snapshot = game.clone();
        assert!(game.apply("invalid-lover-sow", command).is_err());
        assert_eq!(game, snapshot);
    }
    assert!(game.legal_actions().iter().all(|command| !matches!(command, Command::ChooseFarm {
        plan: farm::FarmPlan::Sow { plantings } | farm::FarmPlan::SowWithSmallholder { plantings }, .. }
        if plantings.iter().any(|planting| planting.crop != farm::Crop::Grain || planting.site != new.into()))));
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: farm::FarmPlan::SowWithSmallholder { .. },
                    ..
                }
            )
        })
        .unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("lover-sow", command.clone()).unwrap();
    restored.apply("lover-sow", command.clone()).unwrap();
    assert_eq!(game.apply("lover-sow", command).unwrap(), receipt);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    until(&mut restored, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&4)
    );
    assert_eq!(game.state.players[1].inventory[&Good::Food], 11);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::FarmBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.target == "field-plow"))
            .count(),
        1
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::FarmBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.target == "crop-sow"))
            .count(),
        1
    );
    let committed = game.clone();
    assert!(
        game.apply("lover-other-player-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(game, committed);
}

#[test]
fn g_grain_lover_restricts_many_fields_and_forester_but_ordinary_sowing_does_not() {
    let lover = card(108027);
    let mut game = fixture(
        [
            vec![lover, CardId::Forester, CardId::Scarecrow],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Forester)],
    );
    for _ in 0..7 {
        let cell = game.state.players[0].farm.legal_field_cells()[0];
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0;
    }
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::Scarecrow,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, None),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    let new = game.state.players[0].farm.legal_field_cells()[0];
    game.state.players[0].inventory.insert(Good::Grain, 8);
    game.state.players[0].inventory.insert(Good::Vegetable, 8);
    grain_lover_play(&mut game);
    grain_lover_plow(&mut game, new);
    let grain = farm::Planting {
        site: new.into(),
        crop: farm::Crop::Grain,
    };
    let wood = farm::Planting {
        site: crate::crop_fields::SowSite::Card {
            card: CardId::Forester,
            slot: 0,
        },
        crop: farm::Crop::Wood,
    };
    let plans: Vec<_> = game
        .legal_actions()
        .into_iter()
        .filter_map(|command| {
            if let Command::ChooseFarm { plan, .. } = command {
                Some(plan)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        plans,
        vec![farm::FarmPlan::Sow {
            plantings: vec![grain.clone()]
        }]
    );
    for invalid in [
        farm::FarmPlan::Sow {
            plantings: vec![grain.clone(), wood.clone()],
        },
        farm::FarmPlan::SowWithScarecrow {
            plantings: vec![grain.clone()],
            cell: new,
            smallholder: false,
        },
    ] {
        let rejected = Command::ChooseFarm {
            wood_substitution: None,
            player: 0,
            plan: invalid,
            room_costs: vec![],
            wood_carver: None,
            renovation_cost: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        };
        let before = game.clone();
        assert!(game.apply("lover-invalid-sow", rejected).is_err());
        assert_eq!(game, before);
    }
    choose_g_farm(
        &mut game,
        farm::FarmPlan::Sow {
            plantings: vec![grain],
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&3)
    );
    assert!(
        !game.state.players[0]
            .card_crops
            .goods()
            .contains_key(&Good::Wood)
    );

    let mut ordinary = fixture(
        [vec![CardId::Forester], vec![], vec![], vec![], vec![]],
        &[(0, CardId::Forester)],
    );
    crate::schedule_round_space_for_test(&mut ordinary, "sow_and_bake");
    if !ordinary
        .state
        .spaces
        .iter()
        .any(|space| space.id == "sow_and_bake")
    {
        ordinary.state.spaces.push(round_space("sow_and_bake"));
    }
    place(&mut ordinary, 0, "sow_and_bake");
    until(&mut ordinary, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let sow_wood = farm::FarmPlan::Sow {
        plantings: vec![wood],
    };
    assert!(
        ordinary
            .legal_actions()
            .iter()
            .any(|command| matches!(command,
        Command::ChooseFarm { plan, .. } if plan == &sow_wood))
    );
    choose_g_farm(&mut ordinary, sow_wood);
    until(&mut ordinary, |game| {
        game.state.players[0].card_crops.goods().get(&Good::Wood) == Some(&3)
    });
    assert_eq!(
        ordinary.state.players[0].inventory.get(&Good::Wood),
        Some(&9)
    );
}

#[test]
fn g_grain_lover_can_plow_without_seed_or_decline_sowing() {
    let lover = card(108027);
    for seed in [0, 1] {
        let mut game = fixture([vec![lover], vec![], vec![], vec![], vec![]], &[]);
        if seed > 0 {
            game.state.players[0].inventory.insert(Good::Grain, seed);
        }
        grain_lover_play(&mut game);
        grain_lover_plow(&mut game, farm::CellId::new(2, 0).unwrap());
        assert!(
            game.legal_actions()
                .contains(&Command::FinishAction { player: 0 })
        );
        if seed == 0 {
            assert!(
                !game
                    .legal_actions()
                    .iter()
                    .any(|command| matches!(command, Command::ChooseFarm { .. }))
            );
        }
        apply(&mut game, Command::FinishAction { player: 0 });
        until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.fields().len(), 1);
        assert!(game.state.players[0].farm.crops().is_empty());
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            seed
        );
    }
}

#[test]
fn g_grain_lover_each_farm_body_requires_its_live_physical_source_and_new_field() {
    let lover = card(108027);
    for sow_stage in [false, true] {
        let mut game = fixture([vec![lover], vec![], vec![], vec![], vec![]], &[]);
        game.state.players[0].inventory.insert(Good::Grain, 1);
        grain_lover_play(&mut game);
        let cell = farm::CellId::new(2, 0).unwrap();
        let plan = if sow_stage {
            grain_lover_plow(&mut game, cell);
            farm::FarmPlan::Sow {
                plantings: vec![farm::Planting {
                    site: cell.into(),
                    crop: farm::Crop::Grain,
                }],
            }
        } else {
            farm::FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            }
        };
        choose_g_farm(&mut game, plan);
        until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FarmBody)
        });
        let activation = game.state.card_table.activation(lover).unwrap().event_id;
        let cause = game.allocate_id().unwrap();
        game.state
            .card_table
            .deactivate_occupation(0, lover, activation, cause)
            .unwrap();
        let before = game.clone();
        assert!(game.apply("stale-lover-farm", Command::Advance).is_err());
        assert_eq!(game, before);
    }
    let mut game = fixture([vec![lover], vec![], vec![], vec![], vec![]], &[]);
    game.state.players[0].inventory.insert(Good::Grain, 1);
    grain_lover_play(&mut game);
    let cell = farm::CellId::new(2, 0).unwrap();
    grain_lover_plow(&mut game, cell);
    game.state.pending.as_mut().unwrap().granted_action =
        Some(cards::GrantedAction::SowGrainInNewField {
            cell: farm::CellId::new(3, 0).unwrap(),
        });
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ChooseFarm { .. }))
    );
}

#[test]
fn g_grain_lover_all_tied_total_grain_counts_personal_farm_and_card_stacks() {
    let lover = card(108027);
    let mut game = fixture(
        [
            vec![lover],
            vec![],
            vec![],
            vec![],
            vec![CardId::Woodcutter, CardId::Acreage],
        ],
        &[(0, lover), (4, CardId::Woodcutter), (4, CardId::Acreage)],
    );
    for (player, grain) in game.state.players.iter_mut().zip([3, 4, 1, 1, 1]) {
        player.inventory.insert(Good::Grain, grain);
    }
    let cell = farm::CellId::new(2, 0).unwrap();
    game.state.players[2].farm = Farm::new()
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap()
        .0
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    let source = game
        .state
        .card_table
        .rule_source(4, CardId::Acreage)
        .unwrap();
    game.state.players[4]
        .card_crops
        .sow(source, 0, farm::Crop::Grain, 0)
        .unwrap();
    assert_eq!(
        game.calculate_outcome()
            .scores
            .iter()
            .map(|score| score.cards)
            .collect::<Vec<_>>(),
        vec![0, 2, 2, 0, 2]
    );
    let activation = game.state.card_table.activation(lover).unwrap().event_id;
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, lover, activation, cause)
        .unwrap();
    assert_eq!(
        game.calculate_outcome()
            .scores
            .iter()
            .map(|score| score.cards)
            .collect::<Vec<_>>(),
        vec![0; 5]
    );
}

#[test]
fn g_early_riser_printed_sheep_and_normal_play() {
    let riser = card(108014);
    let definition = cards::card(riser).expect("complete Early Riser");
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(riser).min_players, Some(1));
    assert_eq!(
        cards::on_play(riser, 1).unwrap(),
        vec![cards::Effect::Receive {
            source: riser,
            goods: goods(&[(Good::Sheep, 1)]),
        }]
    );
    normal_card_resume_undo(riser);
}

fn early_riser_animals(game: &mut Game, owner: usize, house_blocked: bool) {
    let cell = farm::CellId::new(2, 0).unwrap();
    game.state.players[owner].farm = Farm::new()
        .plan(farm::FarmPlan::Fence {
            edges: cell.edges().into_iter().collect(),
        })
        .unwrap()
        .0;
    game.state.players[owner].inventory.insert(Good::Sheep, 2);
    if house_blocked {
        game.state.players[owner].inventory.insert(Good::Boar, 1);
    }
    game.state.players[owner].housing = crate::livestock::recommend_housing(
        &game.effective_animal_capacities(owner),
        &game.state.players[owner].inventory,
    )
    .unwrap()
    .placements;
}
fn early_riser_enter(game: &mut Game) {
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(game, |game| {
        game.breeding_observation()
            .is_some_and(|observation| observation.player == 0)
    });
}
#[test]
fn animal_nursery_accepts_early_riser_birth_without_a_cooking_improvement() {
    let riser = CardId::EarlyRiser;
    let nursery = CardId::AnimalNursery;
    let mut game = fixture(
        [vec![riser, nursery], vec![], vec![], vec![], vec![]],
        &[(0, riser), (0, nursery)],
    );
    early_riser_animals(&mut game, 0, true);
    early_riser_enter(&mut game);
    let birth = Command::ChooseBreeding {
        player: 0,
        offspring: goods(&[(Good::Sheep, 1)]),
        placements: vec![farm::AnimalPlacement {
            pen: farm::AnimalPen::Card { card: nursery },
            animal: farm::Animal::Sheep,
            count: 1,
        }],
    };
    assert!(game.legal_actions().contains(&birth));
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ChooseEarlyBreeding { .. }))
    );
    apply(&mut game, birth);
    until(&mut game, |game| game.housing_observation().is_some());
    assert_eq!(game.nursery_animals(0), Some(&goods(&[(Good::Sheep, 1)])));
    assert_eq!(game.early_newborn_budget(0), Some(Inventory::new()));
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
    assert!(
        game.housing_observation()
            .unwrap()
            .recommended
            .released
            .is_empty()
    );
}

#[test]
fn g_early_riser_actual_harvest_unhoused_birth_cooks_once_and_other_players_keep_normal_order() {
    let riser = card(108014);
    let mut game = fixture(
        [vec![riser], vec![], vec![], vec![], vec![]],
        &[(0, riser), (0, CardId::Fireplace2)],
    );
    early_riser_animals(&mut game, 0, true);
    early_riser_animals(&mut game, 1, false);
    early_riser_enter(&mut game);
    let birth = Command::ChooseEarlyBreeding {
        player: 0,
        offspring: goods(&[(Good::Sheep, 1)]),
    };
    assert!(game.legal_actions().contains(&birth));
    assert_eq!(
        game.record_decision(&birth)
            .unwrap()
            .unwrap()
            .resolve(&game)
            .unwrap(),
        birth
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("early-birth-choice", birth.clone()).unwrap();
    assert_eq!(
        game.apply("early-birth-choice", birth.clone()).unwrap(),
        receipt
    );
    restored.apply("early-birth-choice", birth).unwrap();
    assert_eq!(game, restored);
    until(&mut game, |game| {
        game.housing_observation()
            .is_some_and(|housing| housing.player == 0)
    });
    assert_eq!(
        game.early_newborn_budget(0),
        Some(goods(&[(Good::Sheep, 1)]))
    );
    let resumed: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(game, resumed);
    assert_eq!(
        resumed.early_newborn_budget(0),
        game.early_newborn_budget(0)
    );
    let cook = Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index: 1,
        units: 1,
    };
    assert!(game.legal_actions().contains(&cook));
    assert!(!game.legal_actions().contains(&Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index: 1,
        units: 2
    }));
    assert!(game.legal_actions().iter().all(|command| !matches!(command, Command::ChooseHousing { plan, .. } if !plan.released.is_empty())));
    let food = game.state.players[0].inventory[&Good::Food];
    apply(&mut game, cook.clone());
    until(&mut game, |game| game.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    assert_eq!(game.early_newborn_budget(0), Some(Inventory::new()));
    assert!(!game.legal_actions().contains(&cook));
    until(&mut game, |game| game.state.round == 5);
    let trace = &game.state.lifecycle_trace;
    let birth_position = |owner| {
        trace
            .iter()
            .position(|event| {
                event.actor == Some(owner)
                    && matches!(event.result, Some(rounds::LifecycleResult::Breeding { .. }))
            })
            .unwrap()
    };
    let field = trace
        .iter()
        .position(|event| {
            event.operation.target == "harvest-field" && event.boundary == Some(Boundary::Start)
        })
        .unwrap();
    let feeding_end = trace
        .iter()
        .position(|event| {
            event.operation.target == "harvest-feeding" && event.boundary == Some(Boundary::End)
        })
        .unwrap();
    assert!(birth_position(0) < field);
    assert!(birth_position(1) > feeding_end);
    for owner in [0, 1] {
        assert_eq!(
            trace
                .iter()
                .filter(|event| event.operation.target == "harvest-breeding"
                    && event.actor == Some(owner)
                    && event.boundary == Some(Boundary::During))
                .count(),
            1
        );
    }
}
#[test]
fn g_early_riser_keeps_parents_and_cannot_cook_a_newborn_with_available_housing() {
    let riser = card(108014);
    for (fireplace, blocked, expected) in [(false, true, 0), (true, false, 1)] {
        let mut active = vec![(0, riser)];
        if fireplace {
            active.push((0, CardId::Fireplace2));
        }
        let mut game = fixture([vec![riser], vec![], vec![], vec![], vec![]], &active);
        early_riser_animals(&mut game, 0, blocked);
        early_riser_enter(&mut game);
        let offspring = if expected == 0 {
            Inventory::new()
        } else {
            goods(&[(Good::Sheep, 1)])
        };
        apply(
            &mut game,
            Command::ChooseEarlyBreeding {
                player: 0,
                offspring,
            },
        );
        until(&mut game, |game| game.housing_observation().is_some());
        assert_eq!(game.early_newborn_budget(0), Some(Inventory::new()));
        assert!(!game.legal_actions().contains(&Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index: 1,
            units: 1
        }));
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2 + expected);
    }
}

#[test]
fn g_early_riser_cannot_batch_cook_both_newborns_when_one_fits() {
    let riser = card(108014);
    let mut game = fixture(
        [vec![riser], vec![], vec![], vec![], vec![]],
        &[(0, riser), (0, CardId::Fireplace2)],
    );
    let cells = [
        farm::CellId::new(2, 0).unwrap(),
        farm::CellId::new(3, 0).unwrap(),
    ];
    let edges: Vec<_> = cells
        .into_iter()
        .flat_map(|cell| cell.edges())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    game.state.players[0].farm = Farm::new().plan(farm::FarmPlan::Fence { edges }).unwrap().0;
    game.state.players[0].inventory.insert(Good::Sheep, 2);
    game.state.players[0].inventory.insert(Good::Boar, 2);
    game.state.players[0].housing = livestock::recommend_housing(
        &game.effective_animal_capacities(0),
        &game.state.players[0].inventory,
    )
    .unwrap()
    .placements;
    early_riser_enter(&mut game);
    apply(
        &mut game,
        Command::ChooseEarlyBreeding {
            player: 0,
            offspring: goods(&[(Good::Sheep, 1), (Good::Boar, 1)]),
        },
    );
    until(&mut game, |game| {
        game.housing_observation().is_some_and(|h| h.player == 0)
    });
    let both = Command::ConvertCardBatch {
        player: 0,
        selections: [1, 2]
            .into_iter()
            .map(|recipe_index| conversion_batches::CardConversionSelection {
                card: CardId::Fireplace2,
                recipe_index,
                units: 1,
            })
            .collect(),
    };
    let before = game.clone();
    assert!(game.apply("early-two-newborns", both).is_err());
    assert_eq!(game, before);
    let cook = Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index: 1,
        units: 1,
    };
    assert!(game.legal_actions().contains(&cook));
    apply(&mut game, cook);
    until(&mut game, |game| {
        game.housing_observation().is_some_and(|h| h.player == 0)
    });
    assert!(!game.legal_actions().contains(&Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index: 2,
        units: 1,
    }));
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&3));
}

#[test]
fn g_early_riser_steamer_can_cook_unhoused_lamb_using_grain() {
    let riser = card(108014);
    let mut game = fixture(
        [vec![riser, CardId::Steamer], vec![], vec![], vec![], vec![]],
        &[(0, riser), (0, CardId::Steamer)],
    );
    early_riser_animals(&mut game, 0, true);
    game.state.players[0].inventory.insert(Good::Grain, 1);
    early_riser_enter(&mut game);
    let birth = Command::ChooseEarlyBreeding {
        player: 0,
        offspring: goods(&[(Good::Sheep, 1)]),
    };
    assert!(game.legal_actions().contains(&birth));
    apply(&mut game, birth);
    until(&mut game, |game| {
        game.housing_observation().is_some_and(|h| h.player == 0)
    });
    let cook = Command::ConvertCard {
        player: 0,
        card: CardId::Steamer,
        recipe_index: 1,
        units: 1,
    };
    assert!(game.legal_actions().contains(&cook));
    let food = game.state.players[0].inventory[&Good::Food];
    apply(&mut game, cook);
    until(&mut game, |game| {
        game.housing_observation().is_some_and(|h| h.player == 0)
    });
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 4);
}

#[test]
fn g_early_riser_farm_cell_housing_identifies_only_unhoused_calf() {
    let riser = card(108014);
    let mut game = fixture(
        [
            vec![riser, CardId::Sheepdog, CardId::CowBell],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[
            (0, riser),
            (0, CardId::Sheepdog),
            (0, CardId::CowBell),
            (0, CardId::Fireplace2),
        ],
    );
    assert_eq!(game.state.players[0].farm.unused_cells().len(), 13);
    game.state.players[0].inventory.insert(Good::Sheep, 6);
    game.state.players[0].inventory.insert(Good::Cattle, 4);
    let plan = livestock::recommend_housing(
        &game.effective_animal_capacities(0),
        &game.state.players[0].inventory,
    )
    .unwrap();
    assert!(plan.released.is_empty());
    game.state.players[0].housing = plan.placements;
    early_riser_enter(&mut game);
    let birth = Command::ChooseEarlyBreeding {
        player: 0,
        offspring: goods(&[(Good::Sheep, 1), (Good::Cattle, 1)]),
    };
    assert!(game.legal_actions().contains(&birth));
    apply(&mut game, birth);
    until(&mut game, |game| {
        game.housing_observation().is_some_and(|h| h.player == 0)
    });
    assert!(!game.legal_actions().contains(&Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index: 1,
        units: 1,
    }));
    let cook = Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index: 3,
        units: 1,
    };
    assert!(game.legal_actions().contains(&cook));
    apply(&mut game, cook);
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&7));
    assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&4));
    assert!(!game.state.players[0].housing_pending);
}

#[test]
fn g_early_riser_almanac_breeds_once_before_its_field_phase() {
    let riser = card(108014);
    let mut game = fixture(
        [vec![riser, CardId::Almanac], vec![], vec![], vec![], vec![]],
        &[(0, riser)],
    );
    early_riser_animals(&mut game, 0, false);
    place(&mut game, 0, "starting_player");
    select_card(&mut game, 0, CardId::Almanac);
    until(&mut game, |game| {
        game.breeding_observation().is_some_and(|b| b.player == 0)
    });
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| event.actor == Some(0)
                && event.operation.target == "harvest-field"
                && event.boundary == Some(Boundary::Start))
    );
    apply(
        &mut game,
        Command::ChooseEarlyBreeding {
            player: 0,
            offspring: goods(&[(Good::Sheep, 1)]),
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let trace = &game.state.lifecycle_trace;
    let breeding = trace
        .iter()
        .position(|event| {
            event.boundary.is_none()
                && event.actor == Some(0)
                && matches!(event.result, Some(LifecycleResult::Breeding { .. }))
        })
        .unwrap();
    let field = trace
        .iter()
        .position(|event| {
            event.actor == Some(0)
                && event.operation.target == "harvest-field"
                && event.boundary == Some(Boundary::Start)
        })
        .unwrap();
    assert!(breeding < field);
    assert_eq!(
        trace
            .iter()
            .filter(|event| event.boundary.is_none()
                && event.actor == Some(0)
                && matches!(event.result, Some(LifecycleResult::Breeding { .. })))
            .count(),
        1
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&3));
}

#[test]
fn g_early_riser_borrowed_at_almanac_field_before_breeds_before_field_once() {
    let riser = card(108014);
    let mut game = fixture(
        [
            vec![CardId::Almanac, CardId::JackOfAllTrades],
            vec![riser],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::JackOfAllTrades), (1, riser)],
    );
    early_riser_animals(&mut game, 0, false);
    place(&mut game, 0, "starting_player");
    select_card(&mut game, 0, CardId::Almanac);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 0
                && timing.operation.target == "harvest-field"
                && timing.boundary == Boundary::Before
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let timing = game.timing_observation().unwrap();
    let field = timing.operation.clone();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BorrowOccupation {
                owner: 1,
                card: riser,
            },
        },
    );
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_some()
    });
    assert_eq!(
        game.state.card_table.occupation_lease().unwrap().expiry,
        occupation_sources::LeaseExpiry::HarvestPhaseEnd {
            event_id: field.event_id
        }
    );
    until(&mut game, |game| {
        game.breeding_observation()
            .is_some_and(|breeding| breeding.player == 0)
    });
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation == field && event.boundary == Some(Boundary::Start))
    );
    assert!(game.early_breeding_scope(0).is_some());
    apply(
        &mut game,
        Command::ChooseEarlyBreeding {
            player: 0,
            offspring: goods(&[(Good::Sheep, 1)]),
        },
    );
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation == field && event.boundary == Some(Boundary::End))
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let trace = &game.state.lifecycle_trace;
    let births: Vec<_> = trace
        .iter()
        .enumerate()
        .filter(|(_, event)| {
            event.boundary.is_none()
                && event.actor == Some(0)
                && matches!(event.result, Some(LifecycleResult::Breeding { .. }))
        })
        .collect();
    assert_eq!(births.len(), 1);
    let field_start = trace
        .iter()
        .position(|event| event.operation == field && event.boundary == Some(Boundary::Start))
        .unwrap();
    assert!(births[0].0 < field_start);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&3));
}

#[test]
fn g_early_riser_borrowed_before_harvest_has_early_breeding_before() {
    let riser = card(108014);
    let mut game = fixture(
        [
            vec![CardId::JackOfAllTrades],
            vec![riser],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::JackOfAllTrades), (1, riser)],
    );
    early_riser_animals(&mut game, 0, false);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 0
                && timing.operation.target == "harvest"
                && timing.boundary == Boundary::Before
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BorrowOccupation {
                owner: 1,
                card: riser,
            },
        },
    );
    until(&mut game, |game| {
        game.state.card_table.rule_source(0, riser).is_some()
    });
    assert!(game.state.card_table.occupation_lease().is_some());
    until(&mut game, |game| {
        game.breeding_observation().is_some_and(|b| b.player == 0)
    });
    assert!(game.early_breeding_scope(0).is_some());
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.actor == Some(0)
                && event.operation.target == "harvest-breeding"
                && event.boundary == Some(Boundary::Before))
    );
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation.target == "harvest-field"
                && event.boundary == Some(Boundary::Start))
    );
    apply(
        &mut game,
        Command::ChooseEarlyBreeding {
            player: 0,
            offspring: goods(&[(Good::Sheep, 1)]),
        },
    );
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&3));
}

#[test]
fn g_early_riser_shepherd_birth_resolves_big_backer_after_housing() {
    let riser = card(108014);
    let mut game = fixture(
        [
            vec![riser, CardId::Shepherd],
            vec![CardId::BigBacker],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, riser), (0, CardId::Shepherd), (1, CardId::BigBacker)],
    );
    let cells = [
        farm::CellId::new(2, 0).unwrap(),
        farm::CellId::new(3, 0).unwrap(),
        farm::CellId::new(4, 0).unwrap(),
    ];
    let mut edges = BTreeMap::new();
    for cell in cells {
        for edge in cell.edges() {
            *edges.entry(edge).or_insert(0) += 1;
        }
    }
    game.state.players[0].farm = Farm::new()
        .plan(farm::FarmPlan::Fence {
            edges: edges
                .into_iter()
                .filter_map(|(edge, count)| (count == 1).then_some(edge))
                .collect(),
        })
        .unwrap()
        .0;
    game.state.players[0].inventory.insert(Good::Sheep, 4);
    game.state.players[0].housing = livestock::recommend_housing(
        &game.effective_animal_capacities(0),
        &game.state.players[0].inventory,
    )
    .unwrap()
    .placements;
    early_riser_enter(&mut game);
    apply(
        &mut game,
        Command::ChooseEarlyBreeding {
            player: 0,
            offspring: goods(&[(Good::Sheep, 2)]),
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 1
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::BigBacker)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::BigBacker)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key,
            option: EffectOption::BuyReceivedAnimal {
                animal: Good::Sheep,
            },
        },
    );
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&5));
    assert_eq!(game.state.players[1].inventory.get(&Good::Sheep), Some(&1));
    assert!(!game.state.players[0].housing_pending && !game.state.players[1].housing_pending);
}

#[test]
fn g_early_riser_grafter_sees_pre_field_stock_once() {
    let riser = card(108014);
    let mut game = fixture(
        [vec![riser, CardId::Grafter], vec![], vec![], vec![], vec![]],
        &[(0, riser), (0, CardId::Grafter)],
    );
    let cell = farm::CellId::new(2, 0).unwrap();
    game.state.players[0].farm = Farm::new()
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap()
        .0
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory.insert(Good::Grain, 1);
    game.state.players[0].inventory.insert(Good::Vegetable, 2);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "harvest-breeding"
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Grafter)
        })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Grafter)
        .unwrap();
    assert_eq!(
        choice.effect,
        rule_actions::TimingEffect::Receive {
            goods: goods(&[(Good::Vegetable, 1)])
        }
    );
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 2);
    assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 3);
    until(&mut game, |game| game.state.round == 5);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 2);
    assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 3);
}
#[test]
fn g_early_riser_actual_last_action_borrow_expires_before_harvest_order_freezes() {
    let riser = card(108014);
    let jack = CardId::JackOfAllTrades;
    let mut game = fixture(
        [vec![jack], vec![], vec![riser], vec![], vec![]],
        &[(0, jack), (2, riser)],
    );
    early_riser_animals(&mut game, 0, false);
    early_riser_animals(&mut game, 2, false);
    game.state.round = 4;
    game.state.players[0].workers = vec![None, Some("clay_pit".into()), Some("reed_bank".into())];
    for player in game.state.players.iter_mut().skip(1) {
        player.workers.fill(Some("occupation".into()));
    }
    place(&mut game, 0, "forest");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "action-use"
                && timing.boundary == Boundary::End
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == jack)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == jack)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: riser,
            },
        },
    );
    until(&mut game, |game| {
        game.state.card_table.rule_source(0, riser).is_some()
    });
    let borrowed = game.state.card_table.rule_source(0, riser).unwrap();
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
    until(&mut game, |game| game.breeding_observation().is_some());
    assert_eq!(game.breeding_observation().unwrap().player, 2);
    assert!(!game.state.card_table.rule_source_live(borrowed));
    assert!(game.early_breeding_scope(2).is_some());
    until(&mut game, |game| {
        game.breeding_observation()
            .is_some_and(|breeding| breeding.player == 0)
    });
    assert!(game.early_breeding_scope(0).is_none());
    assert!(
        game.legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ChooseBreeding { player: 0, .. }))
    );
}
#[test]
fn g_early_riser_actual_manure_partial_field_harvest_does_not_breed_or_change_full_harvest_clock() {
    let riser = card(108014);
    let mut game = fixture(
        [vec![riser, CardId::Manure], vec![], vec![], vec![], vec![]],
        &[(0, riser)],
    );
    early_riser_animals(&mut game, 0, false);
    assert_eq!(game.card_farm_facts(0).total_animals, 2);
    assert_eq!(
        cards::card(CardId::Manure).unwrap().prerequisite,
        cards::Prerequisite::TotalAnimals { minimum: 2 }
    );
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::Manure,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, None),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    let facts = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, activation, facts, cards::CardPlayTiming::Ordinary)
        .unwrap();
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Manure)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Manure)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| game.state.round == 2);
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation.target == "harvest-breeding")
    );
    assert_eq!(game.state.round_context.harvest_id, None);
}

#[test]
fn g_early_riser_birth_choice_requires_its_actual_source_qualified_phase_entry() {
    let riser = card(108014);
    let mut game = fixture(
        [vec![riser], vec![], vec![], vec![], vec![]],
        &[(0, riser), (0, CardId::Fireplace2)],
    );
    early_riser_animals(&mut game, 0, true);
    early_riser_enter(&mut game);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::Fireplace2)
        .unwrap();
    if let rounds::LifecycleEffect::AwaitBreeding { scope, .. } =
        &mut game.state.lifecycle.front_mut().unwrap().effect
    {
        *scope = rounds::BreedingScope::EarlyNormal { source };
    } else {
        panic!("actual early breeding marker");
    }
    let before = game.clone();
    assert!(
        game.apply(
            "wrong-early-phase-source",
            Command::ChooseEarlyBreeding {
                player: 0,
                offspring: goods(&[(Good::Sheep, 1)])
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn g_alternative_designer_printed_identity_and_normal_play() {
    let designer = card(108001);
    let definition = cards::card(designer).expect("complete Alternative Designer");
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(designer).min_players, Some(1));
}

fn designer_room(
    before: cards::WoodReplacement,
    after: cards::WoodReplacement,
    frame: Option<cards::FrameMaterial>,
    reed: cards::ReedCostPlan,
) -> cards::RoomCostChoice {
    cards::RoomCostChoice::Modified {
        base_card: None,
        substitutions: cards::HouseCostPlan {
            miser: false,
            cat_lover: None,
            spars: None,
            construction_discount: None,
            contractor_resource: None,
            expert_builder: Default::default(),
            reed,
            frame,
            designer: Some(cards::DesignerRoomPlan {
                before_frame: before,
                after_frame: after,
            }),
        },
    }
}
#[test]
fn g_alternative_designer_room_quotas_allow_a_frame_exchange_for_each_material() {
    let designer = card(108001);
    let none = cards::WoodReplacement::default();
    let full = cards::WoodReplacement { clay: 2, stone: 2 };
    let choice = designer_room(none, full, None, cards::ReedCostPlan::Ordinary);
    let unit = cards::quote_room_cost(farm::HouseMaterial::Wood, choice, &[designer]).unwrap();
    assert_eq!(
        unit,
        goods(&[
            (Good::Wood, 1),
            (Good::Reed, 2),
            (Good::Clay, 2),
            (Good::Stone, 2)
        ])
    );
    assert!(
        cards::quote_room_cost(
            farm::HouseMaterial::Wood,
            designer_room(
                full,
                cards::WoodReplacement { clay: 1, stone: 0 },
                None,
                cards::ReedCostPlan::Ordinary
            ),
            &[designer]
        )
        .is_err()
    );
    assert!(cards::quote_room_cost(farm::HouseMaterial::Wood, choice, &[]).is_err());
    let frame = [designer, CardId::FrameBuilder];
    assert_eq!(
        cards::quote_room_cost(
            farm::HouseMaterial::Wood,
            designer_room(
                cards::WoodReplacement { clay: 2, stone: 2 },
                none,
                Some(cards::FrameMaterial::Clay),
                cards::ReedCostPlan::Ordinary,
            ),
            &frame,
        )
        .unwrap(),
        goods(&[(Good::Wood, 2), (Good::Stone, 2), (Good::Reed, 2)])
    );
    assert_eq!(
        cards::quote_room_cost(
            farm::HouseMaterial::Wood,
            designer_room(
                cards::WoodReplacement { clay: 2, stone: 0 },
                none,
                Some(cards::FrameMaterial::Clay),
                cards::ReedCostPlan::Ordinary
            ),
            &frame
        )
        .unwrap(),
        goods(&[(Good::Wood, 4), (Good::Reed, 2)])
    );
    assert_eq!(
        cards::quote_room_cost(
            farm::HouseMaterial::Clay,
            designer_room(
                none,
                cards::WoodReplacement { clay: 1, stone: 0 },
                Some(cards::FrameMaterial::Clay),
                cards::ReedCostPlan::Ordinary
            ),
            &frame
        )
        .unwrap(),
        goods(&[(Good::Clay, 4), (Good::Reed, 2)])
    );
    assert_eq!(
        cards::quote_room_cost(
            farm::HouseMaterial::Clay,
            designer_room(
                none,
                cards::WoodReplacement { clay: 2, stone: 0 },
                None,
                cards::ReedCostPlan::Roofs { clay: 0, wood: 2 }
            ),
            &[designer, CardId::BrushwoodRoof]
        )
        .unwrap(),
        goods(&[(Good::Clay, 7)])
    );
    let costs = cards::room_cost_choices(farm::HouseMaterial::Wood, &frame)
        .unwrap()
        .into_iter()
        .map(|choice| cards::quote_room_cost(farm::HouseMaterial::Wood, choice, &frame).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(costs.len(), costs.iter().collect::<BTreeSet<_>>().len());
    assert!(costs.contains(&goods(&[(Good::Wood, 3), (Good::Reed, 2)])));
    assert!(!costs.contains(&goods(&[(Good::Wood, 2), (Good::Reed, 2)])));

    let mut roofs = vec![
        designer,
        CardId::FrameBuilder,
        CardId::BrushwoodCollector,
        CardId::BrushwoodRoof,
    ];
    for modifiers in [&[][..], &[CardId::Contractor, CardId::Spars][..]] {
        roofs.extend_from_slice(modifiers);
        let material = farm::HouseMaterial::Wood;
        let previous = cards::room_cost_choices_with_discount(
            material,
            &roofs,
            cards::RoomDiscount::default(),
            cards::FrameExchange::Single,
        )
        .unwrap();
        let current = cards::room_cost_choices(material, &roofs).unwrap();
        assert!(current.starts_with(&previous));
        assert!(previous.iter().any(|&choice| matches!(choice,
            cards::RoomCostChoice::Modified { substitutions, .. }
                if substitutions.reed == cards::ReedCostPlan::Collector
                    && substitutions.frame == Some(cards::FrameMaterial::Clay)
                    && cards::quote_room_cost(material, choice, &roofs).unwrap() == goods(&[(Good::Wood, 5)])
        )));
    }

    let mut game = fixture(
        [frame.to_vec(), vec![], vec![], vec![], vec![]],
        &[(0, designer), (0, CardId::FrameBuilder)],
    );
    game.state.players[0].inventory = goods(&[(Good::Wood, 3), (Good::Reed, 2)]);
    place(&mut game, 0, "build_rooms_or_stables");
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    assert!(game.legal_actions().iter().any(|command| matches!(command,
        Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. }
            if rooms.len() == 1 && stables.is_empty()
    )));
    game.state.players[0].inventory = goods(&[(Good::Wood, 6), (Good::Reed, 4)]);
    let build = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
                Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. }
                    if rooms.len() == 2 && stables.is_empty()
            )
        })
        .expect("both wooden rooms are affordable in one action");
    apply(&mut game, build);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert!(game.state.players[0].inventory.is_empty());
}
#[test]
fn g_alternative_designer_stable_fence_replacements_are_exact_unbounded_and_live() {
    let designer = card(108001);
    let replacement = cards::WoodReplacement { clay: 4, stone: 4 };
    assert_eq!(
        cards::quote_wood_replacement(goods(&[(Good::Wood, 8)]), Some(replacement), &[designer])
            .unwrap(),
        goods(&[(Good::Clay, 4), (Good::Stone, 4)])
    );
    assert!(
        cards::quote_wood_replacement(goods(&[(Good::Wood, 7)]), Some(replacement), &[designer])
            .is_err()
    );
    assert!(
        cards::quote_wood_replacement(goods(&[(Good::Wood, 8)]), Some(replacement), &[]).is_err()
    );
    assert!(
        cards::quote_wood_replacement(
            goods(&[(Good::Wood, 8)]),
            Some(cards::WoodReplacement::default()),
            &[designer]
        )
        .is_err()
    );
}
#[test]
fn g_alternative_designer_actual_two_rooms_and_stable_keep_separate_costs_saved_and_undone() {
    let designer = card(108001);
    let mut game = fixture(
        [vec![designer], vec![], vec![], vec![], vec![]],
        &[(0, designer)],
    );
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 2),
        (Good::Clay, 4),
        (Good::Stone, 6),
        (Good::Reed, 4),
    ]);
    let before = game.state.clone();
    place(&mut game, 0, "build_rooms_or_stables");
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let room = designer_room(
        cards::WoodReplacement::default(),
        cards::WoodReplacement { clay: 2, stone: 2 },
        None,
        cards::ReedCostPlan::Ordinary,
    );
    let mut command = Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        player: 0,
        plan: farm::FarmPlan::Build {
            rooms: vec![
                farm::CellId::new(2, 0).unwrap(),
                farm::CellId::new(3, 0).unwrap(),
            ],
            stables: vec![farm::CellId::new(4, 0).unwrap()],
        },
        room_costs: vec![room; 2],
        renovation_cost: None,
        wood_substitution: Some(cards::WoodReplacement { clay: 0, stone: 2 }),
        wood_carver: None,
    };
    let listed = game.legal_actions();
    if listed.contains(&command) {
        let Command::ChooseFarm { room_costs, .. } = &mut command else {
            unreachable!()
        };
        room_costs[0] = designer_room(
            cards::WoodReplacement { clay: 2, stone: 2 },
            cards::WoodReplacement::default(),
            None,
            cards::ReedCostPlan::Ordinary,
        );
    }
    assert!(!listed.contains(&command));
    assert_eq!(
        game.record_decision(&command)
            .unwrap()
            .unwrap()
            .resolve(&game)
            .unwrap(),
        command
    );
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::PaymentBody)
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game
        .apply("designer-first-room-payment", Command::Advance)
        .unwrap();
    assert_eq!(
        game.apply("designer-first-room-payment", Command::Advance)
            .unwrap(),
        receipt
    );
    restored
        .apply("designer-first-room-payment", Command::Advance)
        .unwrap();
    assert_eq!(game, restored);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    let paid = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::PaymentBody)
        .map(|event| event.farm.as_ref().unwrap().cost.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        paid,
        vec![
            goods(&[
                (Good::Wood, 1),
                (Good::Clay, 2),
                (Good::Stone, 2),
                (Good::Reed, 2)
            ]),
            goods(&[
                (Good::Wood, 1),
                (Good::Clay, 2),
                (Good::Stone, 2),
                (Good::Reed, 2)
            ]),
            goods(&[(Good::Stone, 2)])
        ]
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
#[test]
fn g_alternative_designer_actual_fences_need_no_wood_and_reject_source_loss_at_payment() {
    let designer = card(108001);
    let seed = (0..128)
        .find(|&seed| shuffled_round_order(seed)[0] == "fences")
        .unwrap();
    let mut game = fixture_with_seed(
        seed,
        [vec![designer], vec![], vec![], vec![], vec![]],
        &[(0, designer)],
    );
    game.state.players[0].inventory = goods(&[(Good::Clay, 2), (Good::Stone, 2)]);
    place(&mut game, 0, "fences");
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let mut edges = farm::CellId::new(2, 0).unwrap().edges().to_vec();
    edges.sort_unstable();
    let command = Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        player: 0,
        plan: farm::FarmPlan::Fence { edges },
        room_costs: vec![],
        renovation_cost: None,
        wood_substitution: Some(cards::WoodReplacement { clay: 2, stone: 2 }),
        wood_carver: None,
    };
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::PaymentBody)
    });
    let mut stale = game.clone();
    let source = stale
        .state
        .card_table
        .physical_rule_source(0, designer)
        .unwrap();
    let cause = stale.allocate_id().unwrap();
    stale
        .state
        .card_table
        .deactivate_occupation(0, designer, source.activation_event_id, cause)
        .unwrap();
    let before = stale.clone();
    assert!(
        stale
            .apply("inactive-designer-payment", Command::Advance)
            .is_err()
    );
    assert_eq!(stale, before);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(game.state.players[0].farm.used_fence_pieces(), 4);
}

#[test]
fn g_alternative_designer_actual_borrowed_stable_uses_only_borrower_materials() {
    let designer = card(108001);
    let jack = CardId::JackOfAllTrades;
    let mut game = fixture(
        [vec![jack], vec![], vec![designer], vec![], vec![]],
        &[(0, jack), (2, designer)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 1), (Good::Clay, 2), (Good::Wood, 2)]);
    let lender = game.state.players[2].inventory.clone();
    place(&mut game, 0, "build_rooms_or_stables");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == jack)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == jack)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: designer,
            },
        },
    );
    until(&mut game, |game| {
        game.state.card_table.rule_source(0, designer).is_some()
            && game.timing_observation().is_none()
            && game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let source = game.state.card_table.rule_source(0, designer).unwrap();
    assert!(matches!(
        source,
        occupation_sources::RuleSource::Borrowed { .. }
    ));
    let command = Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        player: 0,
        plan: farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![farm::CellId::new(2, 0).unwrap()],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_substitution: Some(cards::WoodReplacement { clay: 2, stone: 0 }),
        wood_carver: None,
    };
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 2)]));
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    assert_eq!(game.state.players[2].inventory, lender);
    assert!(!game.state.card_table.rule_source_live(source));
}

#[test]
fn g_alternative_designer_bounded_build_options_accept_an_unlisted_payment() {
    let designer = CardId::AlternativeDesigner;
    let mut game = fixture(
        [vec![designer], vec![], vec![], vec![], vec![]],
        &[(0, designer)],
    );
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 10),
        (Good::Clay, 10),
        (Good::Stone, 10),
        (Good::Reed, 4),
    ]);
    place(&mut game, 0, "build_rooms_or_stables");
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let domain = game
        .observe(0)
        .unwrap()
        .farm_payment_domain
        .expect("construction payment domain");
    assert!(game.observe(1).unwrap().farm_payment_domain.is_none());
    assert!(domain.truncated);
    assert!(!domain.room_cost_choices.is_empty());
    assert!(!domain.wood_substitutions.is_empty());
    assert_eq!(domain.inventory, game.state.players[0].inventory);
    let rooms = vec![
        farm::CellId::new(2, 0).unwrap(),
        farm::CellId::new(3, 0).unwrap(),
    ];
    let stables = vec![
        farm::CellId::new(4, 0).unwrap(),
        farm::CellId::new(2, 1).unwrap(),
        farm::CellId::new(3, 1).unwrap(),
        farm::CellId::new(4, 1).unwrap(),
    ];
    let actions = game.legal_actions();
    let same_layout = actions.iter().filter(|command| matches!(command,
        Command::ChooseFarm { plan: FarmPlan::Build { rooms: r, stables: s }, wood_carver: None, .. }
            if r == &rooms && s == &stables)).count();
    assert!((1..=64).contains(&same_layout));
    let mut unlisted = None;
    'search: for clay1 in 0..=2 {
        for stone1 in 0..=2 {
            for clay2 in 0..=2 {
                for stone2 in 0..=2 {
                    let room = |clay, stone| {
                        designer_room(
                            cards::WoodReplacement { clay, stone },
                            cards::WoodReplacement {
                                clay: 2 - clay,
                                stone: 2 - stone,
                            },
                            None,
                            cards::ReedCostPlan::Ordinary,
                        )
                    };
                    let command = Command::ChooseFarm {
                        construction_payment: None,
                        decline_hedge_keeper: false,
                        player: 0,
                        plan: FarmPlan::Build {
                            rooms: rooms.clone(),
                            stables: stables.clone(),
                        },
                        room_costs: vec![room(clay1, stone1), room(clay2, stone2)],
                        renovation_cost: None,
                        wood_substitution: Some(cards::WoodReplacement { clay: 4, stone: 4 }),
                        wood_carver: None,
                    };
                    if !actions.contains(&command) {
                        unlisted = Some(command);
                        break 'search;
                    }
                }
            }
        }
    }
    let command = unlisted.expect("at least one equivalent valid payment is not enumerated");
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert_eq!(game.state.players[0].farm.stables().len(), 4);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Wood, 8), (Good::Clay, 2), (Good::Stone, 2)])
    );
}

#[test]
fn g_stone_crane_designer_bounds_copied_room_options_and_accepts_unlisted_payment() {
    let mut game = fixture_with_seed(
        7,
        [
            vec![
                CardId::Academic,
                CardId::AlternativeDesigner,
                CardId::StoneCrane,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[
            (0, CardId::Academic),
            (0, CardId::AlternativeDesigner),
            (0, CardId::StoneCrane),
        ],
    );
    game.state.current_player = Some(1);
    game.state.players[1].inventory = goods(&[(Good::Wood, 15), (Good::Reed, 6)]);
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 10),
        (Good::Clay, 10),
        (Good::Stone, 10),
        (Good::Reed, 6),
    ]);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 1 && pending.stage == Stage::ActionChoice)
    });
    let rooms = vec![
        farm::CellId::new(2, 0).unwrap(),
        farm::CellId::new(3, 0).unwrap(),
        farm::CellId::new(4, 0).unwrap(),
    ];
    apply(
        &mut game,
        Command::ChooseFarm {
            player: 1,
            plan: FarmPlan::Build {
                rooms: rooms.clone(),
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary; 3],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "house-extend"
                && timing.boundary == Boundary::After
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::StoneCrane)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::StoneCrane)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 0 && pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    let domain = game
        .observe(0)
        .unwrap()
        .farm_payment_domain
        .expect("copy payment domain");
    assert!(domain.truncated);
    assert!(game.observe(1).unwrap().farm_payment_domain.is_none());
    let actions = game.legal_actions();
    let count = actions.iter().filter(|command| matches!(command,
        Command::ChooseFarm { plan: FarmPlan::Build { rooms: actual, stables }, wood_carver: None, .. }
            if actual == &rooms && stables.is_empty())).count();
    assert!((1..=64).contains(&count));
    let mut unlisted = None;
    'find: for a in 0..9 {
        for b in 0..9 {
            for c in 0..9 {
                let room = |variant: u32| cards::RoomCostChoice::Modified {
                    base_card: None,
                    substitutions: cards::HouseCostPlan {
                        miser: false,
                        cat_lover: None,
                        spars: None,
                        construction_discount: Some(Good::Wood),
                        contractor_resource: None,
                        expert_builder: Default::default(),
                        reed: cards::ReedCostPlan::Ordinary,
                        frame: None,
                        designer: Some(cards::DesignerRoomPlan {
                            before_frame: cards::WoodReplacement {
                                clay: variant / 3,
                                stone: variant % 3,
                            },
                            after_frame: cards::WoodReplacement {
                                clay: 2 - variant / 3,
                                stone: 2 - variant % 3,
                            },
                        }),
                    },
                };
                let command = Command::ChooseFarm {
                    player: 0,
                    plan: FarmPlan::Build {
                        rooms: rooms.clone(),
                        stables: vec![],
                    },
                    room_costs: vec![room(a), room(b), room(c)],
                    renovation_cost: None,
                    wood_substitution: None,
                    wood_carver: None,
                    construction_payment: None,
                    decline_hedge_keeper: false,
                };
                if !actions.contains(&command) {
                    unlisted = Some(command);
                    break 'find;
                }
            }
        }
    }
    apply(&mut game, unlisted.expect("valid copy payment not listed"));
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 5);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Wood, 10), (Good::Clay, 4), (Good::Stone, 4)])
    );
}

fn fish_seller_key(game: &mut Game) -> BoundaryKey {
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == card(108017))
                && !timing
                    .choices
                    .iter()
                    .any(|choice| choice.execution == abilities::Execution::Mandatory)
        })
    });
    game.timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == card(108017))
        .unwrap()
        .key
}
fn fish_seller_game(food: u32, extras: &[CardId]) -> Game {
    let seller = card(108017);
    let mut active = vec![(0, seller)];
    active.extend(extras.iter().map(|&id| (0, id)));
    let mut hand = vec![seller];
    hand.extend(
        extras
            .iter()
            .copied()
            .filter(|&id| cards::metadata(id).kind != cards::CardKind::MajorImprovement),
    );
    let mut game = fixture([hand, vec![], vec![], vec![], vec![]], &active);
    game.state.players[0].inventory.clear();
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, food)]);
    game
}
#[test]
fn g_fish_seller_exact_prices_two_items_and_exhaustive_choices() {
    use crate::fishing_purchases::{candidates, price};
    for (good, cost) in [
        (Good::Wood, 1),
        (Good::Clay, 1),
        (Good::Reed, 1),
        (Good::Stone, 1),
        (Good::Grain, 2),
        (Good::Sheep, 2),
        (Good::Boar, 2),
        (Good::Vegetable, 3),
        (Good::Cattle, 3),
    ] {
        assert_eq!(price(&goods(&[(good, 2)]), cost * 2), Ok(cost * 2));
        assert!(price(&goods(&[(good, 2)]), cost * 2 - 1).is_err());
        assert!(price(&goods(&[(good, 3)]), 100).is_err());
    }
    assert!(price(&goods(&[(Good::Food, 1)]), 10).is_err());
    assert!(price(&goods(&[(Good::Wood, 0)]), 10).is_err());
    assert!(price(&Inventory::new(), 10).is_err());
    assert!(price(&goods(&[(Good::Wood, u32::MAX)]), u32::MAX).is_err());
    let all = candidates(6);
    assert_eq!(all.len(), 54);
    assert_eq!(all.iter().cloned().collect::<BTreeSet<_>>().len(), 54);
    assert!(all.iter().all(|items| price(items, 6).is_ok()));
    assert_eq!(candidates(1).len(), 4);
    assert!(candidates(0).is_empty());
}
#[test]
fn g_fish_seller_actual_fishing_excludes_bonus_food_and_pays_before_receipts_saved_and_undone() {
    let mut game = fish_seller_game(2, &[CardId::FishingRod]);
    let before = game.state.clone();
    place(&mut game, 0, "fishing");
    let key = fish_seller_key(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 3);
    assert_eq!(
        game.timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|c| c.key == key)
            .unwrap()
            .effect,
        rule_actions::TimingEffect::BuyFishingItems { budget: 2 }
    );
    let rejected = game.clone();
    assert!(
        game.apply(
            "fish-too-expensive",
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: rule_actions::EffectOption::BuyFishingItems {
                    items: goods(&[(Good::Cattle, 1)])
                },
            }
        )
        .is_err()
    );
    assert_eq!(game, rejected);
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::BuyFishingItems {
            items: goods(&[(Good::Clay, 1), (Good::Stone, 1)]),
        },
    };
    assert!(game.legal_actions().contains(&command));
    let decision = game.record_decision(&command).unwrap().unwrap();
    assert_eq!(decision.resolve(&game).unwrap(), command);
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "goods-pay" && step.event.boundary.is_none()
        })
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let mut stale = game.clone();
    let source = stale
        .state
        .card_table
        .physical_rule_source(0, card(108017))
        .unwrap();
    let cause = stale.allocate_id().unwrap();
    stale
        .state
        .card_table
        .deactivate_occupation(0, card(108017), source.activation_event_id, cause)
        .unwrap();
    let old = stale.clone();
    assert!(stale.apply("fish-stale-pay", Command::Advance).is_err());
    assert_eq!(stale, old);
    let accepted = game.apply("fish-actual-pay", Command::Advance).unwrap();
    assert_eq!(
        game.apply("fish-actual-pay", Command::Advance).unwrap(),
        accepted
    );
    restored.apply("fish-actual-pay", Command::Advance).unwrap();
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 1), (Good::Clay, 1), (Good::Stone, 1)])
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
#[test]
fn g_fish_seller_actual_animals_cook_without_housing_and_cannot_fund_more_purchases() {
    let mut game = fish_seller_game(4, &[CardId::Fireplace2]);
    place(&mut game, 0, "fishing");
    let key = fish_seller_key(&mut game);
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BuyFishingItems {
                items: goods(&[(Good::Sheep, 2)]),
            },
        },
    );
    until(&mut game, |game| game.housing_observation().is_some());
    assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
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
            units: 2,
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 4)]));
    assert!(
        game.apply(
            "fish-cooked-buy-again",
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: rule_actions::EffectOption::BuyFishingItems {
                    items: goods(&[(Good::Cattle, 1)])
                }
            }
        )
        .is_err()
    );
}
#[test]
fn g_fish_seller_actual_borrowed_fishing_is_one_borrower_purchase_and_expires() {
    let seller = card(108017);
    let jack = CardId::JackOfAllTrades;
    let mut game = fixture(
        [vec![jack], vec![], vec![seller], vec![], vec![]],
        &[(0, jack), (2, seller)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, 2)]);
    let lender = game.state.players[2].inventory.clone();
    place(&mut game, 0, "fishing");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == jack)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == jack)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: seller,
            },
        },
    );
    let key = fish_seller_key(&mut game);
    let source = game.state.card_table.rule_source(0, seller).unwrap();
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BuyFishingItems {
                items: goods(&[(Good::Wood, 1), (Good::Stone, 1)]),
            },
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Wood, 1), (Good::Stone, 1)])
    );
    assert_eq!(game.state.players[2].inventory, lender);
    assert!(!game.state.card_table.rule_source_live(source));
}

#[test]
fn g_fish_seller_fisherman_rod_and_big_backer_keep_fishing_budget_and_purchase_receipt() {
    let seller = card(108017);
    let mut game = fixture(
        [
            vec![seller, CardId::Fisherman],
            vec![CardId::FishingRod, CardId::BigBacker],
            vec![],
            vec![],
            vec![],
        ],
        &[
            (0, seller),
            (0, CardId::Fisherman),
            (1, CardId::FishingRod),
            (1, CardId::BigBacker),
        ],
    );
    game.state.players[0].inventory.clear();
    game.state.players[1].inventory = goods(&[(Good::Food, 2)]);
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, 5)]);
    place(&mut game, 0, "fishing");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Fisherman)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::Fisherman)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let key = fish_seller_key(&mut game);
    assert!(
        game.timing_observation()
            .unwrap()
            .choices
            .iter()
            .any(|choice| choice.key == key
                && choice.effect == rule_actions::TimingEffect::BuyFishingItems { budget: 5 })
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&9));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&3));
    let over_budget = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::BuyFishingItems {
            items: goods(&[(Good::Cattle, 2)]),
        },
    };
    assert!(!game.legal_actions().contains(&over_budget));
    let before = game.clone();
    assert!(
        game.apply("fish-seller-bonus-is-not-budget", over_budget)
            .is_err()
    );
    assert_eq!(game, before);
    let mut mixed_purchase = game.clone();
    apply(
        &mut mixed_purchase,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyFishingItems {
                items: goods(&[(Good::Wood, 1), (Good::Sheep, 1)]),
            },
        },
    );
    until(&mut mixed_purchase, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        mixed_purchase.state.players[0].inventory,
        goods(&[(Good::Food, 6), (Good::Wood, 1), (Good::Sheep, 1)])
    );
    assert_eq!(
        mixed_purchase.state.players[1].inventory,
        goods(&[(Good::Food, 3)])
    );
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyFishingItems {
                items: goods(&[(Good::Sheep, 2)]),
            },
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 1
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::BigBacker)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::BigBacker)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key,
            option: EffectOption::BuyReceivedAnimal {
                animal: Good::Sheep,
            },
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 7), (Good::Sheep, 1)])
    );
    assert_eq!(
        game.state.players[1].inventory,
        goods(&[(Good::Food, 1), (Good::Sheep, 1)])
    );
}

fn headmaster_stored_food(game: &Game, player: usize) -> u32 {
    game.headmaster_food(player).map_or(0, |(_, food)| food)
}
fn headmaster_deposit(game: &mut Game, player: usize, occupation: CardId) {
    place(game, player, "p5_occupation_or_family_growth");
    select_card(game, player, occupation);
    until(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}
fn headmaster_payment_choice(
    game: &mut Game,
    player: usize,
    occupation: CardId,
    amount: u32,
) -> Command {
    until(game, |game| {
        game.legal_actions().iter().any(|command| matches!(command,
        Command::ChooseCard { player: actor, card, cost: CostChoice::OccupationCardFood { budget, .. } }
        if *actor == player && *card == occupation && budget.maximum.get() == amount))
    });
    game.legal_actions().into_iter().find(|command| matches!(command,
        Command::ChooseCard { player: actor, card, cost: CostChoice::OccupationCardFood { budget, .. } }
        if *actor == player && *card == occupation && budget.maximum.get() == amount)).unwrap()
}
#[test]
fn g_headmaster_does_not_count_another_players_job_seeker_once_played() {
    let mut game = fixture(
        [
            vec![CardId::Headmaster],
            vec![CardId::JobSeeker],
            vec![CardId::Woodcutter],
            vec![],
            vec![],
        ],
        &[(0, CardId::Headmaster)],
    );
    headmaster_deposit(&mut game, 1, CardId::JobSeeker);
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    place(&mut game, 2, "occupation");
    select_card(&mut game, 2, CardId::Woodcutter);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(headmaster_stored_food(&game, 0), 1);
}

#[test]
fn g_headmaster_other_play_stores_supply_food_and_owner_pays_exact_card_stock() {
    let headmaster = CardId::Headmaster;
    let mut game = fixture(
        [
            vec![headmaster, CardId::ClayWorker],
            vec![CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, headmaster)],
    );
    let initial = game.state.players[0].inventory.clone();
    headmaster_deposit(&mut game, 1, CardId::Woodcutter);
    assert_eq!(headmaster_stored_food(&game, 0), 1);
    assert_eq!(game.state.players[0].inventory, initial);
    game.state.players[0].inventory.remove(&Good::Food);
    game.state.current_player = Some(0);
    let before = game.state.clone();
    place(&mut game, 0, "occupation");
    let choice = headmaster_payment_choice(&mut game, 0, CardId::ClayWorker, 1);
    apply(&mut game, choice);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("headmaster-payment", Command::Advance).unwrap();
    assert_eq!(
        game.apply("headmaster-payment", Command::Advance).unwrap(),
        receipt
    );
    restored
        .apply("headmaster-payment", Command::Advance)
        .unwrap();
    assert_eq!(game, restored);
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    assert!(game.state.trace.iter().any(|entry| matches!(&entry.card, Some(fact) if fact.card == CardId::ClayWorker && fact.result.is_some() && fact.payment.get(&Good::Food) == Some(&1) && fact.card_food.is_some())));
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
#[test]
fn g_headmaster_new_deposit_funds_educator_and_does_not_enter_personal_food() {
    let mut game = fixture(
        [
            vec![CardId::Headmaster, CardId::Educator, CardId::ClayWorker],
            vec![CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Headmaster), (0, CardId::Educator)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    place(&mut game, 1, "p5_occupation_or_family_growth");
    select_card(&mut game, 1, CardId::Woodcutter);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Headmaster)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert!(
        timing
            .choices
            .iter()
            .all(|choice| choice.source_card != CardId::Educator)
    );
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Headmaster)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Educator)
        })
    });
    assert_eq!(headmaster_stored_food(&game, 0), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Educator)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let choice = headmaster_payment_choice(&mut game, 0, CardId::ClayWorker, 1);
    apply(&mut game, choice);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::ClayWorker)
    );
}
#[test]
fn g_headmaster_payment_rejects_stale_activation_at_actual_payment_body() {
    let mut game = fixture(
        [
            vec![CardId::Headmaster, CardId::ClayWorker],
            vec![CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Headmaster)],
    );
    headmaster_deposit(&mut game, 1, CardId::Woodcutter);
    place(&mut game, 0, "occupation");
    let choice = headmaster_payment_choice(&mut game, 0, CardId::ClayWorker, 1);
    apply(&mut game, choice);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
    });
    let activation = game
        .state
        .card_table
        .activation(CardId::Headmaster)
        .unwrap()
        .event_id;
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, CardId::Headmaster, activation, cause)
        .unwrap();
    let before = game.clone();
    assert!(
        game.apply("stale-headmaster-payment", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn g_headmaster_card_food_covers_printed_extra_food_and_rejects_other_payments() {
    let mut game = fixture(
        [
            vec![CardId::Headmaster, CardId::Chief, CardId::Spices],
            vec![CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Headmaster)],
    );
    headmaster_deposit(&mut game, 1, CardId::Woodcutter);
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    place(&mut game, 0, "occupation");
    let choice = headmaster_payment_choice(&mut game, 0, CardId::Chief, 1);
    apply(&mut game, choice);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    assert!(game.state.trace.iter().any(|entry| matches!(&entry.card, Some(fact) if fact.card == CardId::Chief && fact.result.is_some() && fact.payment.get(&Good::Food) == Some(&3))));
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::Headmaster)
        .unwrap();
    let cost = CostChoice::OccupationCardFood {
        budget: cards::CardFoodBudget {
            source,
            maximum: std::num::NonZeroU32::MIN,
        },
        base: Box::new(CostChoice::Resources),
    };
    assert!(
        game.state
            .card_table
            .plan_play_with_conditions(
                0,
                CardId::Spices,
                cost,
                game.card_play_conditions(0, None),
                1
            )
            .is_err()
    );
}
#[test]
fn g_headmaster_score_counts_only_physical_card_food_with_four_and_five_player_divisors() {
    let game = fixture(
        [vec![CardId::Headmaster], vec![], vec![], vec![], vec![]],
        &[(0, CardId::Headmaster)],
    );
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::Headmaster)
        .unwrap();
    let states = [card_animals::CardAnimalState {
        source,
        holding: card_animals::CardAnimalHolding::StoredGoods {
            goods: goods(&[(Good::Food, 11)]),
        },
    }];
    let owned = [CardId::Headmaster];
    let played = [(CardId::Headmaster, source.activation_event_id())];
    let empty = Inventory::new();
    for (count, expected) in [(4, 3), (5, 2)] {
        let players: Vec<_> = (0..count)
            .map(|player| cards::ScorePlayerContext {
                hand_size: 0,
                family_members: 2,
                external_crops: Inventory::new(),
                worked_people_in_round14: 0,
                goods_harvested_in_round14: 0,
                mastermind_bonus_icon_plays: 0,
                farm: &game.state.players[player].farm,
                inventory: &empty,
                housing: &[],
                owned_cards: if player == 0 { &owned } else { &[] },
                played_cards: if player == 0 { &played } else { &[] },
            })
            .collect();
        let score = cards::evaluate_end_score(
            &cards::ScoreContext {
                players: &players,
                card_animal_states: &states,
            },
            0,
            cards::BaseScore {
                farm: game.state.players[0].farm.score(&empty),
                family: 6,
                begging: 0,
                animals: 0,
            },
        )
        .unwrap();
        assert_eq!(score.cards, expected);
    }
}
#[test]
fn g_headmaster_real_borrowing_keeps_lender_food_and_expires_new_borrowed_deposit() {
    let jack = CardId::JackOfAllTrades;
    let apprentice = CardId::FishermansApprentice;
    let mut game = fixture(
        [
            vec![jack],
            vec![apprentice, CardId::Woodcutter],
            vec![CardId::Headmaster],
            vec![],
            vec![],
        ],
        &[(0, jack), (1, apprentice), (2, CardId::Headmaster)],
    );
    let lender_before = game.state.players[2].inventory.clone();
    place(&mut game, 0, "fishing");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == jack)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == jack)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: CardId::Headmaster,
            },
        },
    );
    until(&mut game, |game| {
        game.state
            .card_table
            .rule_source(0, CardId::Headmaster)
            .is_some()
    });
    let borrowed = game
        .state
        .card_table
        .rule_source(0, CardId::Headmaster)
        .unwrap();
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == apprentice)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == apprentice)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 1, key });
    select_card(&mut game, 1, CardId::Woodcutter);
    until(&mut game, |game| {
        headmaster_stored_food(game, 0) == 1 && headmaster_stored_food(game, 2) == 1
    });
    assert_eq!(game.state.players[2].inventory, lender_before);
    let foreign_payment = cards::CardFoodPayment {
        source: game
            .state
            .card_table
            .rule_source(2, CardId::Headmaster)
            .unwrap(),
        amount: std::num::NonZeroU32::MIN,
    };
    assert!(game.validate_card_food_payment(0, foreign_payment).is_err());
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    until(&mut restored, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert!(!game.state.card_table.rule_source_live(borrowed));
    assert!(
        !game
            .state
            .card_animal_states
            .iter()
            .any(|state| state.source == borrowed)
    );
    assert_eq!(headmaster_stored_food(&game, 2), 1);
}

#[test]
fn g_headmaster_food_pays_fishermans_apprentice_actual_upfront_actor_fee() {
    let mut game = fixture(
        [
            vec![
                CardId::Headmaster,
                CardId::FishermansApprentice,
                CardId::ClayWorker,
            ],
            vec![CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Headmaster), (0, CardId::FishermansApprentice)],
    );
    headmaster_deposit(&mut game, 1, CardId::Woodcutter);
    game.state.players[0].inventory.remove(&Good::Food);
    let actor_before = game.state.players[2]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    place(&mut game, 2, "fishing");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::FishermansApprentice)
        })
    });
    let choice = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseEffectOption { option, .. }
        if matches!(option, rule_actions::EffectOption::OccupationGrantCardFood { .. }))
        })
        .expect("explicit on-card upfront fee choice");
    apply(&mut game, choice);
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    select_card(&mut game, 0, CardId::ClayWorker);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert_eq!(
        game.state.players[2].inventory.get(&Good::Food),
        Some(&(actor_before + 2))
    );
    assert!(game.state.lifecycle_trace.iter().any(|entry| matches!(&entry.result, Some(rounds::LifecycleResult::PlayerTransfer { recipient: 2, goods }) if goods.get(&Good::Food) == Some(&1))));
}

#[test]
fn g_headmaster_apprentice_card_food_fee_replays_from_normal_deal() {
    let mut game = Game::with_decks(487, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Headmaster)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::FishermansApprentice)
    );

    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    select_card(&mut game, 0, CardId::Headmaster);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    select_card(&mut game, 1, card(108005));
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(headmaster_stored_food(&game, 0), 1);

    until(&mut game, |game| {
        game.state.round == 2
            && game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
            && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    select_card(&mut game, 0, CardId::FishermansApprentice);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "fishing".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    player: 0,
                    option: rule_actions::EffectOption::OccupationGrantCardFood { .. },
                    ..
                }
            )
        })
    });
    let choice = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    player: 0,
                    option: rule_actions::EffectOption::OccupationGrantCardFood { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, choice);
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    player: 0,
                    cost: CostChoice::Resources,
                    ..
                }
            )
        })
    });
    let occupation = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    player: 0,
                    cost: CostChoice::Resources,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, occupation);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });

    let record = game.record();
    assert!(
        record
            .commands
            .iter()
            .any(|decision| matches!(&decision.command,
                crate::record::RecordDecision::ChooseOccupationGrantCardFood {
                    player: 0,
                    source: crate::record::OccupationFeeReference::Physical { source },
                    amount, ..
                } if source.card == CardId::Headmaster && source.owner == 0 && amount.get() == 1
            ))
    );
    assert_eq!(record.replay().unwrap().game().state, game.state);
}

#[test]
fn g_headmaster_student_uses_card_food_for_drawn_printed_cost_after_fee_discount() {
    let mut game = fixture(
        [
            vec![CardId::Headmaster, CardId::PerpetualStudent, CardId::Chief],
            vec![CardId::Woodcutter],
            vec![],
            vec![CardId::TeacherOfNations],
            vec![],
        ],
        &[
            (0, CardId::Headmaster),
            (0, CardId::PerpetualStudent),
            (3, CardId::TeacherOfNations),
        ],
    );
    headmaster_deposit(&mut game, 1, CardId::Woodcutter);
    game.state.players[0].inventory.clear();
    place(&mut game, 0, "occupation");
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    let choice = game.legal_actions().into_iter().find(|command| matches!(command,
        Command::ChooseRandomOccupation { cost: CostChoice::OccupationCardFood { base, .. }, .. } if matches!(&**base, CostChoice::OccupationFeeDiscount { .. }))
    ).expect("card Food can pay drawn intrinsic Food even when the ordinary fee is zero");
    apply(&mut game, choice);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Chief)
    );
    assert!(game.state.trace.iter().any(|entry| matches!(&entry.card, Some(fact) if fact.card == CardId::Chief && fact.result.is_some() && fact.payment.get(&Good::Food) == Some(&2) && fact.occupation_fee_discount.is_some() && fact.card_food.is_some())));
}
#[test]
fn g_headmaster_stored_food_remains_unavailable_during_actual_feeding() {
    let mut game = fixture(
        [
            vec![CardId::Headmaster, CardId::Pilgrim],
            vec![CardId::Woodcutter, CardId::Auctioneer],
            vec![],
            vec![],
            vec![],
        ],
        &[
            (0, CardId::Headmaster),
            (0, CardId::Pilgrim),
            (1, CardId::Auctioneer),
        ],
    );
    headmaster_deposit(&mut game, 1, CardId::Woodcutter);
    game.state.players[0].inventory.clear();
    assert_eq!(game.personal_supply_card_food(0), 0);

    let mut round = game.clone();
    round.state.phase = Phase::RoundStart;
    round.state.round = 7;
    round.state.current_player = None;
    let operation = round.operation("round", None).unwrap();
    round.state.round_context.round_id = operation.event_id;
    let event = LifecycleStep::new(
        Phase::RoundStart,
        7,
        &operation,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    )
    .event;
    round
        .enter_timing(rule_actions::TimingContext::from_lifecycle(&event).unwrap())
        .unwrap();
    let mut auction = round.clone();
    until(&mut round, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Pilgrim)
        })
    });
    let choice = round
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::Pilgrim)
        .unwrap();
    let rule_actions::TimingEffect::ChooseReceive { options } = choice.effect else {
        panic!("Pilgrim reward options required")
    };
    assert!(options.contains(&goods(&[(Good::Food, 1)])));
    until(&mut auction, |g| g.active_auction().is_some());
    let state = auction.observe(0).unwrap().auction.unwrap();
    assert_eq!(state.maximum_bid, 0);
    let forbidden = Command::BidAuction {
        player: 0,
        auction: state.auction,
        food: 1,
    };
    assert!(!auction.legal_actions().contains(&forbidden));
    let before = auction.clone();
    assert!(
        auction
            .apply("headmaster-not-auction-food", forbidden)
            .is_err()
    );
    assert_eq!(auction, before);
    assert_eq!(headmaster_stored_food(&auction, 0), 1);

    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    let feeding = game.feeding_observation().unwrap();
    assert_eq!(feeding.available_food, 0);
    assert_eq!(headmaster_stored_food(&game, 0), 1);
    let before = game.clone();
    assert!(
        game.apply("feed-on-card-food", Command::Feed { player: 0, food: 1 })
            .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn g_headmaster_normal_paid_play_preserves_save_retry_undo_and_semantic_public_record() {
    let (mut game, own, other) = (0..128)
        .filter_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap();
            if !game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Headmaster)
            {
                return None;
            }
            let own = game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .iter()
                .copied()
                .find(|&card| {
                    card != CardId::Headmaster
                        && cards::metadata(card).kind == cards::CardKind::Occupation
                        && cards::card(card).is_ok_and(|definition| {
                            definition.prerequisite == cards::Prerequisite::None
                                && definition.additional_play_cost.is_empty()
                        })
                })?;
            let other = game
                .state
                .card_table
                .hand(1)
                .unwrap()
                .iter()
                .copied()
                .find(|&card| {
                    card != CardId::JobSeeker
                        && cards::metadata(card).kind == cards::CardKind::Occupation
                        && cards::card(card).is_ok_and(|definition| {
                            definition.prerequisite == cards::Prerequisite::None
                                && definition.additional_play_cost.is_empty()
                                && definition.abilities.iter().all(|ability| {
                                    ability.trigger.target != cards::Target::CardPlay
                                })
                        })
                })?;
            Some((game, own, other))
        })
        .next()
        .expect("normal E/G deal supports a paid Headmaster occupation");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    select_card(&mut game, 0, CardId::Headmaster);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.current_player, Some(1));
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    select_card(&mut game, 1, other);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(headmaster_stored_food(&game, 0), 1);
    for _ in 0..10 {
        if game.state.phase != Phase::Work {
            break;
        }
        let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { space, .. }
            if matches!(space.as_str(), "forest" | "clay_pit" | "reed_bank" | "fishing" | "day_laborer" | "grain_seeds" | "p5_wood_4" | "p5_clay_3" | "p5_reed_stone_wood"))).expect("ordinary empty first-round resource space");
        apply(&mut game, command);
        until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
    }
    until(&mut game, |game| {
        game.state.round == 2 && game.state.phase == Phase::Work && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.current_player, Some(0));
    let before = game.state.clone();
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let choice = headmaster_payment_choice(&mut game, 0, own, 1);
    apply(&mut game, choice);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game
        .apply("headmaster-normal-payment", Command::Advance)
        .unwrap();
    assert_eq!(
        game.apply("headmaster-normal-payment", Command::Advance)
            .unwrap(),
        receipt
    );
    restored
        .apply("headmaster-normal-payment", Command::Advance)
        .unwrap();
    assert_eq!(game, restored);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(headmaster_stored_food(&game, 0), 0);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

fn oldest_fixture(owner: usize, round: u8, actor_room: bool, extra: Option<CardId>) -> Game {
    let mut hands: [Vec<CardId>; PLAYER_COUNT] = std::array::from_fn(|_| vec![]);
    hands[owner].push(CardId::OldestOccupation);
    let mut active = vec![(owner, CardId::OldestOccupation)];
    if let Some(extra) = extra {
        hands[0].push(extra);
        active.push((0, extra));
    }
    let mut game = fixture(hands, &active);
    game.state.round = round;
    if actor_room {
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Build {
                rooms: vec![farm::CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0;
    }
    game
}
fn oldest_choose(game: &mut Game) -> abilities::BoundaryKey {
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::OldestOccupation)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::OldestOccupation)
        .unwrap()
        .key;
    apply(game, Command::ChooseEffect { player: 0, key });
    key
}
fn oldest_finish_growth(game: &mut Game) {
    until(game, |game| game.state.players[0].workers.len() == 3);
    until(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].workers[0].as_deref(),
        Some("day_laborer")
    );
    assert_eq!(
        game.state.players[0].workers[2].as_deref(),
        Some("day_laborer")
    );
    assert!(game.state.players[0].newborns.contains(&2));
    let fact = game
        .state
        .trace
        .iter()
        .find_map(|entry| entry.family.as_ref())
        .unwrap();
    assert_eq!(
        fact.origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::OldestOccupation
        }
    );
    assert!(fact.requires_room);
}
#[test]
fn g_oldest_occupation_owner_grows_free_on_the_actual_day_laborer_person() {
    let mut game = oldest_fixture(0, 5, true, Some(CardId::Understudy));
    let food = game.state.players[0].inventory[&Good::Food];
    place(&mut game, 0, "day_laborer");
    oldest_choose(&mut game);
    oldest_finish_growth(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
    assert_eq!(game.space_occupants("day_laborer").len(), 2);
    assert!(
        game.placement_permission(0, WorkerRef::Family { index: 1 }, "day_laborer")
            .is_err()
    );
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(event.result, Some(LifecycleResult::PlayerTransfer { .. })))
    );
}
#[test]
fn g_oldest_occupation_peer_pays_day_laborer_food_to_the_actual_source_user_once() {
    let mut game = oldest_fixture(2, 5, true, None);
    game.state.players[0].inventory.remove(&Good::Food);
    let owner_food = game.state.players[2].inventory[&Good::Food];
    place(&mut game, 0, "day_laborer");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::OldestOccupation)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::OldestOccupation)
        .unwrap()
        .key;
    let command = Command::ChooseEffect { player: 0, key };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("oldest-peer-fee", command.clone()).unwrap();
    assert_eq!(
        game.apply("oldest-peer-fee", command.clone()).unwrap(),
        receipt
    );
    restored.apply("oldest-peer-fee", command).unwrap();
    assert_eq!(game, restored);
    oldest_finish_growth(&mut game);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[2].inventory[&Good::Food], owner_food + 2);
    assert_eq!(game.state.players[2].workers.len(), 2);
    let payments: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| match &event.result {
            Some(LifecycleResult::PlayerTransfer { recipient, goods }) => {
                Some((*recipient, goods.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(payments, vec![(2, goods(&[(Good::Food, 2)]))]);
}
#[test]
fn g_oldest_occupation_round_and_actual_actors_room_bound_the_offer() {
    for (round, room, extra) in [
        (4, true, None),
        (5, false, None),
        (5, false, Some(CardId::SkiInstructor)),
    ] {
        let mut game = oldest_fixture(2, round, room, extra);
        game.state.players[2].farm = game.state.players[2]
            .farm
            .plan(farm::FarmPlan::Build {
                rooms: vec![farm::CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0;
        place(&mut game, 0, "day_laborer");
        for _ in 0..150 {
            if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
                break;
            }
            assert!(
                !game.timing_observation().is_some_and(|timing| timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::OldestOccupation)),
                "round={round} room={room}"
            );
            progress(&mut game);
        }
        assert_eq!(game.state.players[0].workers.len(), 2);
    }
}
#[test]
fn g_oldest_occupation_pulley_builds_a_room_before_the_same_completed_action_growth() {
    let mut game = oldest_fixture(2, 5, false, Some(CardId::Pulley));
    place(&mut game, 0, "day_laborer");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Pulley)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Pulley)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseFarm { plan: farm::FarmPlan::Build { rooms, .. }, .. } if !rooms.is_empty()))
    });
    let build = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: farm::FarmPlan::Build { rooms, .. }, .. } if !rooms.is_empty())).unwrap();
    apply(&mut game, build);
    oldest_choose(&mut game);
    oldest_finish_growth(&mut game);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
}

#[test]
fn g_oldest_occupation_stale_source_rejects_growth_body_atomically() {
    let mut game = oldest_fixture(2, 5, true, None);
    place(&mut game, 0, "day_laborer");
    oldest_choose(&mut game);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::FamilyGrowBody)
    });
    let source = game
        .state
        .card_table
        .rule_source(2, CardId::OldestOccupation)
        .unwrap();
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(
            2,
            CardId::OldestOccupation,
            source.activation_event_id(),
            cause,
        )
        .unwrap();
    let before = game.clone();
    assert!(game.apply("oldest-stale-birth", Command::Advance).is_err());
    assert_eq!(game, before);
    assert_eq!(game.state.players[0].workers.len(), 2);
}
#[test]
fn g_oldest_occupation_real_borrower_grows_free_without_payments_to_the_physical_lender() {
    let mut game = oldest_fixture(2, 5, true, Some(CardId::JackOfAllTrades));
    let lender_before = game.state.players[2].inventory.clone();
    let own_food = game.state.players[0].inventory[&Good::Food];
    place(&mut game, 0, "day_laborer");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: CardId::OldestOccupation,
            },
        },
    );
    until(&mut game, |game| {
        game.state
            .card_table
            .rule_source(0, CardId::OldestOccupation)
            .is_some()
    });
    let borrowed = game
        .state
        .card_table
        .rule_source(0, CardId::OldestOccupation)
        .unwrap();
    assert!(matches!(
        borrowed,
        occupation_sources::RuleSource::Borrowed { .. }
    ));
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::OldestOccupation)
        })
    });
    let physical_offer = game.timing_observation().unwrap();
    assert!(
        physical_offer
            .choices
            .iter()
            .any(|choice| choice.source_card == CardId::OldestOccupation
                && matches!(choice.key, abilities::BoundaryKey::Ability { .. }))
    );
    apply(&mut game, Command::FinishTiming { player: 0 });
    let key = oldest_choose(&mut game);
    assert!(matches!(
        key,
        abilities::BoundaryKey::BorrowedAbility { .. }
    ));
    oldest_finish_growth(&mut game);
    assert_eq!(game.state.players[2].inventory, lender_before);
    assert_eq!(game.state.players[0].inventory[&Good::Food], own_food + 1);
    assert!(
        game.state
            .card_table
            .rule_source(0, CardId::OldestOccupation)
            .is_none()
    );
}
#[test]
fn g_oldest_occupation_owner_undo_restores_both_family_and_action_food() {
    let mut game = oldest_fixture(0, 5, true, None);
    let before = game.state.clone();
    place(&mut game, 0, "day_laborer");
    oldest_choose(&mut game);
    oldest_finish_growth(&mut game);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_oldest_occupation_growth_does_not_turn_day_laborer_into_a_family_growth_space() {
    let mut game = oldest_fixture(0, 5, true, Some(CardId::Clapper));
    let cell = farm::CellId::new(3, 0).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Plow {
            cells: vec![cell],
            source: ploughs::PlowSource::Ordinary,
        })
        .unwrap()
        .0;
    game.state.players[0].inventory.insert(Good::Grain, 1);
    let (farm, stock) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap();
    game.state.players[0].farm = farm;
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &stock).unwrap();
    let before = game.state.players[0].farm.clone();
    place(&mut game, 0, "day_laborer");
    oldest_choose(&mut game);
    oldest_finish_growth(&mut game);
    assert_eq!(game.state.players[0].farm, before);
    assert!(!cards::family_growth_space("day_laborer", 5));
}
#[test]
fn g_oldest_occupation_growth_fee_cannot_use_real_headmaster_card_food() {
    let mut game = fixture(
        [
            vec![CardId::Headmaster],
            vec![CardId::Woodcutter],
            vec![CardId::OldestOccupation],
            vec![],
            vec![],
        ],
        &[(0, CardId::Headmaster), (2, CardId::OldestOccupation)],
    );
    headmaster_deposit(&mut game, 1, CardId::Woodcutter);
    let (source, amount) = game.headmaster_food(0).unwrap();
    assert_eq!(amount, 1);
    let action = cards::GrantedAction::AfterPayingSourceOwner {
        payment: goods(&[(Good::Food, 2)]),
        action: Box::new(cards::GrantedAction::FamilyGrowth {
            source: CardId::OldestOccupation,
            room_rule: cards::FamilyGrowthRoomRule::VacantRoomsOnly,
            count: 1,
        }),
    };
    assert!(
        game.occupation_grant_card_food_choices(0, &action)
            .is_empty()
    );
    assert!(
        game.occupation_grant_personal_payment(
            0,
            &action,
            Some(cards::CardFoodPayment {
                source,
                amount: std::num::NonZeroU32::MIN
            })
        )
        .is_err()
    );
    assert_eq!(headmaster_stored_food(&game, 0), 1);
}

#[test]
fn g_oldest_occupation_newborn_stacks_on_worker_one_when_that_worker_used_day_laborer() {
    let mut game = oldest_fixture(0, 5, true, None);
    game.state.current_player = Some(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "day_laborer".into(),
        },
    );
    oldest_choose(&mut game);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].workers,
        vec![None, Some("day_laborer".into()), Some("day_laborer".into())]
    );
    assert!(game.state.players[0].newborns.contains(&2));
}

#[test]
fn g_oldest_occupation_late_bloomer_cannot_interrupt_paid_growth() {
    let mut game = oldest_fixture(2, 5, true, Some(CardId::LateBloomer));
    for player in 1..PLAYER_COUNT {
        game.state.players[player].workers.resize(3, None);
        game.state.players[player].farm = game.state.players[player]
            .farm
            .plan(farm::FarmPlan::Build {
                rooms: vec![farm::CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0;
    }
    place(&mut game, 0, "day_laborer");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::OldestOccupation)
        })
    });
    let adult = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::GrowAdultFamily { player: 0, .. }))
        .expect("Late Bloomer is usable before accepting the offer");
    oldest_choose(&mut game);
    until(&mut game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.player == 0 && pending.stage == Stage::FamilyGrowthChoice
        })
    });
    assert!(!game.legal_actions().contains(&adult));
    let before = game.clone();
    assert!(
        game.apply("oldest-forbid-adult-interruption", adult)
            .is_err()
    );
    assert_eq!(game, before);
    oldest_finish_growth(&mut game);
    assert!(game.state.players[0].newborns.contains(&2));
}

#[test]
fn g_oldest_occupation_third_party_jack_receives_the_day_laborers_fee() {
    let mut game = fixture(
        [
            vec![],
            vec![CardId::JackOfAllTrades],
            vec![CardId::OldestOccupation],
            vec![],
            vec![],
        ],
        &[(1, CardId::JackOfAllTrades), (2, CardId::OldestOccupation)],
    );
    game.state.round = 5;
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![farm::CellId::new(2, 0).unwrap()],
            stables: vec![],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory.remove(&Good::Food);
    let borrower_food = game.state.players[1].inventory[&Good::Food];
    let lender_food = game.state.players[2].inventory[&Good::Food];
    place(&mut game, 0, "day_laborer");
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 1
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: CardId::OldestOccupation,
            },
        },
    );
    for _ in 0..200 {
        if game.timing_observation().is_some_and(|timing| {
            timing.player == 0
                && timing.choices.iter().any(|choice| {
                    choice.source_card == CardId::OldestOccupation
                        && matches!(choice.key, abilities::BoundaryKey::BorrowedAbility { .. })
                })
        }) {
            break;
        }
        if let Some(timing) = game.timing_observation() {
            apply(
                &mut game,
                Command::FinishTiming {
                    player: timing.player,
                },
            );
        } else {
            progress(&mut game);
        }
    }
    let timing = game
        .timing_observation()
        .expect("borrowed offer follows the physical offer");
    let key = timing
        .choices
        .iter()
        .find(|choice| {
            choice.source_card == CardId::OldestOccupation
                && matches!(choice.key, abilities::BoundaryKey::BorrowedAbility { .. })
        })
        .expect("the borrower provides the offer")
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    oldest_finish_growth(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        borrower_food + 1
    );
    assert_eq!(game.state.players[2].inventory[&Good::Food], lender_food);
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result,
        Some(LifecycleResult::PlayerTransfer { recipient: 1, goods: paid }) if paid == &goods(&[(Good::Food, 2)])
    )));
}
