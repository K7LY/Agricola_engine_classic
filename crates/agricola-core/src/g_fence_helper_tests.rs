use super::*;
use crate::farm::{CellId, FarmPlan};
use crate::occupation_sources::RuleSource;
use crate::rounds::{LifecycleResult, LifecycleSubject};

#[track_caller]
fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("fence-helper-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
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
            .or_else(|| ["day_laborer", "fishing", "reed_bank", "clay_pit", "forest", "p5_wood_4", "p5_clay_3", "p5_reed_stone_wood"].into_iter().find_map(|space|
                legal.iter().find(|command| matches!(command, Command::Place { space: actual, .. } if actual == space))).cloned())
            .or_else(|| game.recommend()).expect("bounded Helper continuation")
    };
    apply(game, command);
}

#[track_caller]
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..700 {
        if ready(game) {
            return;
        }
        progress(game);
    }
    panic!("Helper boundary not reached");
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn amount(game: &Game, player: usize, good: Good) -> u32 {
    game.state.players[player]
        .inventory
        .get(&good)
        .copied()
        .unwrap_or(0)
}

fn fixture(hands: [Vec<CardId>; PLAYER_COUNT], active: &[(usize, CardId)]) -> Game {
    let mut game = Game::new(781, 0).unwrap();
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 10),
            (Good::Wood, 10),
            (Good::Clay, 10),
            (Good::Stone, 10),
            (Good::Reed, 10),
        ]);
    }
    for &(owner, card) in active {
        let plan = game
            .state
            .card_table
            .prepare_play_with_conditions(
                owner,
                card,
                &game.state.players[owner].inventory,
                CostChoice::Resources,
                game.card_play_conditions(owner, Some(0)),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state.card_table.commit_play(plan, activation).unwrap();
    }
    game
}

fn place(game: &mut Game, player: usize, worker: usize, space: &str) {
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
}

fn play(game: &mut Game, player: usize, card: CardId) {
    let command = Command::ChooseCard {
        player,
        card,
        cost: CostChoice::Resources,
    };
    until(game, |g| g.legal_actions().contains(&command));
    apply(game, command);
}

fn cell(x: u8, y: u8) -> CellId {
    CellId::new(x, y).unwrap()
}

fn fence(player: usize, edges: Vec<farm::EdgeId>) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player,
        plan: FarmPlan::Fence { edges },
        room_costs: vec![],
        wood_carver: None,
        decline_hedge_keeper: false,
        renovation_cost: None,
    }
}

fn fence_choice(game: &Game, player: usize, count: Option<usize>) -> Command {
    game.legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
                Command::ChooseFarm { player: actor, plan: FarmPlan::Fence { edges }, .. }
                    if *actor == player && count.is_none_or(|count| edges.len() == count)
            )
        })
        .expect("ordinary legal fencing choice")
}

fn helper_offer(game: &Game, player: usize) -> Option<abilities::BoundaryKey> {
    game.timing_observation()
        .filter(|timing| timing.player == player)
        .and_then(|timing| {
            timing
                .choices
                .into_iter()
                .find(|choice| choice.source_card == CardId::FenceHelper)
                .map(|choice| choice.key)
        })
}

fn helper_fixture() -> Game {
    let mut game = fixture(
        [
            vec![CardId::FenceHelper],
            vec![CardId::MiniPasture],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::FenceHelper)],
    );
    game.state.current_player = Some(1);
    game
}

fn build_mini(game: &mut Game, worker: usize) {
    place(game, 1, worker, "starting_player");
    play(game, 1, CardId::MiniPasture);
    until(game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    player: 1,
                    plan: FarmPlan::Fence { .. },
                    ..
                }
            )
        })
    });
    let command = fence_choice(game, 1, Some(4));
    apply(game, command);
}

fn finish_without_helper(game: &mut Game) {
    for _ in 0..300 {
        assert!(
            game.timing_observation().is_none_or(|timing| timing
                .choices
                .iter()
                .all(|choice| choice.source_card != CardId::FenceHelper)),
            "non-construction or ineligible source offered Helper"
        );
        if settled(game) {
            return;
        }
        progress(game);
    }
    panic!("non-Helper operation did not settle");
}

fn reject(game: &mut Game, request: &str, command: Command) {
    let before = game.clone();
    assert!(game.apply(request, command).is_err());
    assert!(*game == before, "rejected Helper input mutated the game");
}

fn snapshot(game: &Game) -> Game {
    let value = serde_json::to_value(game).unwrap();
    let restored: Game = serde_json::from_value(value).unwrap();
    assert!(
        restored == *game,
        "snapshot changed the live Helper operation"
    );
    restored
}

fn assert_transfer(game: &Game, source: RuleSource, actor: usize, recipient: usize, trigger: u64) {
    let transfers: Vec<_> = game.state.lifecycle_trace.iter().filter(|entry|
        entry.boundary.is_none() && entry.operation.target == "goods-transfer"
            && entry.actor == Some(actor) && entry.operation.parent_event_id == Some(trigger)
            && matches!(&entry.subject, Some(LifecycleSubject::AbilityPayment { source: payment, goods: paid })
                if payment.source == source && payment.trigger_event_id == trigger && paid == &goods(&[(Good::Food, 1)]))
            && matches!(&entry.result, Some(LifecycleResult::PlayerTransfer { recipient: receiver, goods: paid })
                if *receiver == recipient && paid == &goods(&[(Good::Food, 1)]))
    ).collect();
    assert_eq!(
        transfers.len(),
        1,
        "one actual Food transfer per accepted Helper claim"
    );
}

#[test]
fn g_fence_helper_requires_positive_actual_build_and_another_player() {
    let inventory = goods(&[(Good::Food, 1), (Good::Wood, 8)]);
    let empty = Inventory::new();
    for (actor_is_owner, fences_built, boundary, expected) in [
        (false, 0, Boundary::After, false),
        (false, 1, Boundary::After, true),
        (false, 4, Boundary::After, true),
        (true, 4, Boundary::After, false),
        (false, 4, Boundary::Before, false),
    ] {
        let context = cards::TriggerContext {
            target: cards::Target::FenceBuild,
            boundary,
            actor_is_owner,
            owner_inventory: &inventory,
            owner_farm: cards::FarmFacts::default(),
            action_space: None,
            current_round_action_space: None,
            card_facts: cards::TriggerFacts::default(),
            played_card: None,
            conversion_source_card: None,
            cause_is_action: false,
            taken: &empty,
            taken_from_action_space: &empty,
            retained_from_action_space: None,
            actual_conversion_input: &empty,
            actual_conversion_output: &empty,
            farm_change: cards::FarmChangeFacts {
                fences_built,
                ..Default::default()
            },
            family_counts: cards::FamilyCountFacts::default(),
            completed_action_branches: &[],
            take_requested_goods: &[],
            round: 1,
        };
        assert_eq!(
            cards::trigger_effect(CardId::FenceHelper, 0, &context)
                .unwrap()
                .is_some(),
            expected,
            "actor_is_owner={actor_is_owner}, actual fences built={fences_built}, boundary={boundary:?}"
        );
    }
}

#[test]
fn g_fence_helper_real_mini_pasture_transfers_once_then_pays_normal_wood_and_resumes_parent() {
    let mut game = helper_fixture();
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::FenceHelper)
        .unwrap();
    build_mini(&mut game, 0);
    until(&mut game, |g| helper_offer(g, 0).is_some());
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "fence-build");
    assert_eq!(timing.boundary, Boundary::After);
    let trigger = timing.operation.event_id;
    let key = helper_offer(&game, 0).unwrap();
    assert_eq!(game.state.players[1].farm.fences().len(), 4);
    assert_eq!(
        amount(&game, 1, Good::Wood),
        10,
        "Mini Pasture's actual four fences are free"
    );
    assert_eq!(amount(&game, 1, Good::Food), 8);
    let mut restored = snapshot(&game);
    let command = Command::ChooseEffect { player: 0, key };
    let receipt = game.apply("mini-helper", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("mini-helper", command.clone()).unwrap(), receipt);
    assert!(game == once, "retry duplicated the accepted transfer");
    assert_eq!(restored.apply("mini-helper", command).unwrap(), receipt);
    assert!(game == restored, "saved Helper selection diverged");
    assert_eq!(amount(&game, 0, Good::Food), 9);
    assert_eq!(amount(&game, 1, Good::Food), 9);
    assert_transfer(&game, source, 0, 1, trigger);
    reject(&mut game, "empty-helper-fence", fence(0, vec![]));
    let build = fence_choice(&game, 0, Some(4));
    let before_build = game.clone();
    let receipt = game.apply("paid-helper-build", build.clone()).unwrap();
    assert_eq!(
        game.apply("paid-helper-build", build.clone()).unwrap(),
        receipt
    );
    assert_eq!(restored.apply("paid-helper-build", build).unwrap(), receipt);
    let mut at_payment = snapshot(&game);
    until(&mut game, settled);
    until(&mut restored, settled);
    until(&mut at_payment, settled);
    assert!(
        game == restored && game == at_payment,
        "saved paid child failed to resume its Mini Pasture parent"
    );
    assert_eq!(before_build.state.players[0].farm.fences().len(), 0);
    assert_eq!(game.state.players[0].farm.fences().len(), 4);
    assert_eq!(amount(&game, 0, Good::Wood), 6);
    assert_eq!(amount(&game, 0, Good::Food), 9);
    assert_transfer(&game, source, 0, 1, trigger);
    assert!(
        game.state
            .card_table
            .hand(2)
            .unwrap()
            .contains(&CardId::MiniPasture),
        "Mini Pasture passes left after its committed child finishes"
    );
    assert_eq!(
        game.state.players[0].workers.iter().flatten().count(),
        0,
        "a Helper grant uses no extra worker"
    );
    assert_eq!(game.state.players[1].workers.iter().flatten().count(), 1);
    let builds: BTreeSet<_> = game
        .state
        .trace
        .iter()
        .filter(|event| {
            event.stage == Stage::FarmBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.target == "fence-build")
        })
        .filter_map(|event| event.operation.as_ref().map(|operation| operation.event_id))
        .collect();
    assert_eq!(builds.len(), 2);
}

#[test]
fn g_fence_helper_unaffordable_or_empty_child_is_unavailable_and_rejected_atomically() {
    for (food, wood) in [(0, 10), (1, 3)] {
        let mut game = helper_fixture();
        game.state.players[0].inventory.insert(Good::Food, food);
        game.state.players[0].inventory.insert(Good::Wood, wood);
        let source = game
            .state
            .card_table
            .rule_source(0, CardId::FenceHelper)
            .unwrap();
        build_mini(&mut game, 0);
        finish_without_helper(&mut game);
        assert_eq!(amount(&game, 0, Good::Food), food);
        assert_eq!(amount(&game, 0, Good::Wood), wood);
        assert_eq!(amount(&game, 1, Good::Food), 8);
        assert_eq!(game.state.players[0].farm.fences().len(), 0);
        reject(
            &mut game,
            "unavailable-helper",
            Command::ChooseEffect {
                player: 0,
                key: source.boundary_key(0),
            },
        );
    }
}

#[test]
fn g_fence_helper_real_jack_lease_and_physical_owner_chain_pay_each_immediate_builder() {
    let mut game = fixture(
        [
            vec![CardId::JackOfAllTrades],
            vec![CardId::FenceHelper, CardId::MiniPasture],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::JackOfAllTrades), (1, CardId::FenceHelper)],
    );
    game.state.current_player = Some(1);
    place(&mut game, 1, 0, "starting_player");
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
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
            option: EffectOption::BorrowOccupation {
                owner: 1,
                card: CardId::FenceHelper,
            },
        },
    );
    until(&mut game, |g| {
        g.state.card_table.occupation_lease().is_some()
    });
    let lease = game.state.card_table.occupation_lease().unwrap();
    let borrowed = lease.rule_source();
    let physical = game
        .state
        .card_table
        .rule_source(1, CardId::FenceHelper)
        .unwrap();
    assert_eq!(borrowed.user(), 0);
    assert_eq!(borrowed.physical(), physical.physical());
    assert_eq!(borrowed.stock().card, CardId::JackOfAllTrades);
    assert_eq!(
        amount(&game, 0, Good::Food),
        9,
        "real Jack lease costs Food1"
    );
    play(&mut game, 1, CardId::MiniPasture);
    until(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    player: 1,
                    plan: FarmPlan::Fence { .. },
                    ..
                }
            )
        })
    });
    let mini = fence_choice(&game, 1, Some(4));
    apply(&mut game, mini);
    until(&mut game, |g| helper_offer(g, 0).is_some());
    let first_trigger = game.timing_observation().unwrap().operation.event_id;
    let borrowed_key = helper_offer(&game, 0).unwrap();
    assert_eq!(borrowed_key, borrowed.boundary_key(0));
    let choose = Command::ChooseEffect {
        player: 0,
        key: borrowed_key,
    };
    let receipt = game.apply("borrowed-helper", choose.clone()).unwrap();
    assert_eq!(game.apply("borrowed-helper", choose).unwrap(), receipt);
    assert_transfer(&game, borrowed, 0, 1, first_trigger);
    let mut restored = snapshot(&game);
    let first_child = fence_choice(&game, 0, Some(4));
    apply(&mut game, first_child.clone());
    apply(&mut restored, first_child);
    until(&mut game, |g| helper_offer(g, 1).is_some());
    until(&mut restored, |g| helper_offer(g, 1).is_some());
    assert!(
        game == restored,
        "saved borrowed child changed its enclosing work turn"
    );
    assert_eq!(game.state.card_table.occupation_lease(), Some(lease));
    let second_trigger = game.timing_observation().unwrap().operation.event_id;
    assert_ne!(first_trigger, second_trigger);
    let physical_key = helper_offer(&game, 1).unwrap();
    assert_eq!(physical_key, physical.boundary_key(0));
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 1,
            key: physical_key,
        },
    );
    assert_transfer(&game, physical, 1, 0, second_trigger);
    let existing = game.state.players[1]
        .farm
        .fences()
        .iter()
        .copied()
        .collect();
    reject(&mut game, "cannot-rebuild-mini-fences", fence(1, existing));
    let second_child = fence_choice(&game, 1, None);
    let Command::ChooseFarm {
        plan: FarmPlan::Fence { ref edges },
        ..
    } = second_child
    else {
        unreachable!()
    };
    let paid_edges = edges.len() as u32;
    apply(&mut game, second_child);
    until(&mut game, |g| helper_offer(g, 0).is_some());
    assert_eq!(
        helper_offer(&game, 0),
        Some(borrowed_key),
        "the same live source can answer a distinct positive operation, without a false round quota"
    );
    let third_trigger = game.timing_observation().unwrap().operation.event_id;
    assert_ne!(third_trigger, first_trigger);
    assert_ne!(third_trigger, second_trigger);
    apply(&mut game, Command::FinishTiming { player: 0 });
    until(&mut game, settled);
    assert_eq!(amount(&game, 0, Good::Food), 9);
    assert_eq!(amount(&game, 1, Good::Food), 8);
    assert_eq!(amount(&game, 0, Good::Wood), 6);
    assert_eq!(amount(&game, 1, Good::Wood), 10 - paid_edges);
    assert_transfer(&game, borrowed, 0, 1, first_trigger);
    assert_transfer(&game, physical, 1, 0, second_trigger);
    assert!(game.state.card_table.occupation_lease().is_none());
    assert!(!game.state.card_table.rule_source_live(borrowed));
    assert!(game.state.card_table.rule_source_live(physical));
    reject(
        &mut game,
        "expired-helper-lease",
        Command::ChooseEffect {
            player: 0,
            key: borrowed_key,
        },
    );
    assert!(
        game.state
            .card_table
            .hand(2)
            .unwrap()
            .contains(&CardId::MiniPasture)
    );
}

#[test]
fn g_fence_helper_actual_snitch_deactivation_stops_later_unselected_offers() {
    let mut game = fixture(
        [
            vec![CardId::FenceHelper, CardId::Snitch],
            vec![CardId::MiniPasture],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::FenceHelper)],
    );
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::FenceHelper)
        .unwrap();
    place(&mut game, 0, 0, "occupation");
    play(&mut game, 0, CardId::Snitch);
    until(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::DeactivateOccupation {
                        card: CardId::FenceHelper,
                        ..
                    },
                    ..
                }
            )
        })
    });
    let deactivate = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::DeactivateOccupation {
                        card: CardId::FenceHelper,
                        ..
                    },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, deactivate);
    until(&mut game, settled);
    assert!(!game.state.card_table.rule_source_live(source));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FenceHelper)
    );
    let food = amount(&game, 0, Good::Food);
    build_mini(&mut game, 0);
    finish_without_helper(&mut game);
    assert_eq!(amount(&game, 0, Good::Food), food);
    assert_eq!(game.state.players[0].farm.fences().len(), 0);
    assert_eq!(amount(&game, 1, Good::Food), 8);
    reject(
        &mut game,
        "face-down-helper",
        Command::ChooseEffect {
            player: 0,
            key: source.boundary_key(0),
        },
    );
}

#[test]
fn g_fence_helper_real_markers_and_rearrangement_do_not_construct_fences() {
    use z_animal_fences::FarmCardMovement;
    for card in [CardId::Maypole, CardId::HopsField, CardId::DozingBull] {
        let active = if card == CardId::DozingBull {
            vec![(0, CardId::FenceHelper), (1, card)]
        } else {
            vec![(0, CardId::FenceHelper)]
        };
        let mut game = fixture(
            [
                vec![CardId::FenceHelper],
                vec![card],
                vec![],
                vec![],
                vec![],
            ],
            &active,
        );
        game.state.current_player = Some(1);
        let movement = match card {
            CardId::Maypole => FarmCardMovement::PlaceMaypole { cell: cell(4, 2) },
            CardId::HopsField => {
                game.state.players[1].farm = Farm::new()
                    .plan(FarmPlan::Plow {
                        cells: vec![cell(4, 2)],
                        source: PlowSource::Ordinary,
                    })
                    .unwrap()
                    .0;
                FarmCardMovement::PlaceHopsField {
                    cell: cell(4, 2),
                    fences: 4,
                }
            }
            _ => {
                game.state.players[1].farm = Farm::new()
                    .plan(FarmPlan::Fence {
                        edges: cell(2, 0).edges().to_vec(),
                    })
                    .unwrap()
                    .0;
                game.state.players[1].inventory.insert(Good::Cattle, 1);
                game.state.players[1].housing = vec![farm::AnimalPlacement {
                    pen: farm::AnimalPen::Pasture { anchor: cell(2, 0) },
                    animal: farm::Animal::Cattle,
                    count: 1,
                }];
                FarmCardMovement::RearrangeFences {
                    edges: cell(3, 0).edges().to_vec(),
                    placements: vec![farm::AnimalPlacement {
                        pen: farm::AnimalPen::Pasture { anchor: cell(3, 0) },
                        animal: farm::Animal::Cattle,
                        count: 1,
                    }],
                }
            }
        };
        if card != CardId::DozingBull {
            place(&mut game, 1, 0, "starting_player");
            play(&mut game, 1, card);
            until(&mut game, |g| {
                g.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == card)
                })
            });
        }
        let source = game.state.card_table.rule_source(1, card).unwrap();
        let key = if card == CardId::DozingBull {
            source.boundary_key(0)
        } else {
            game.timing_observation()
                .unwrap()
                .choices
                .iter()
                .find(|choice| choice.source_card == card)
                .unwrap()
                .key
        };
        let before = game.state.players[1].farm.clone();
        let helper_food = amount(&game, 0, Good::Food);
        assert!(
            game.preview_card_farm_movement(1, &movement).is_ok(),
            "the submitted marker/movement has a legal current plan"
        );
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 1,
                key,
                option: EffectOption::FarmCardMovement {
                    movement: movement.clone(),
                },
            },
        );
        finish_without_helper(&mut game);
        assert_eq!(amount(&game, 0, Good::Food), helper_food);
        assert_eq!(game.state.players[0].farm.fences().len(), 0);
        assert!(game.state.trace.iter().all(|event| {
            event
                .operation
                .as_ref()
                .is_none_or(|op| op.target != "fence-build")
        }));
        assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none()
            && matches!(&event.result, Some(LifecycleResult::CardFarmMovement { movement: actual, .. }) if *actual == movement)));
        match card {
            CardId::Maypole => assert_eq!(game.state.players[1].farm.used_fence_pieces(), 1),
            CardId::HopsField => assert_eq!(game.state.players[1].farm.hops_fence_count(), 4),
            _ => {
                assert_eq!(
                    game.state.players[1].farm.fences().len(),
                    before.fences().len()
                );
                assert_ne!(game.state.players[1].farm.fences(), before.fences());
                assert_eq!(amount(&game, 1, Good::Cattle), 1);
                assert_eq!(
                    game.state.players[1].housing,
                    vec![farm::AnimalPlacement {
                        pen: farm::AnimalPen::Pasture { anchor: cell(3, 0) },
                        animal: farm::Animal::Cattle,
                        count: 1,
                    }]
                );
            }
        }
    }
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
            "viewer {viewer}: replay changed the complete observation"
        );
    }
}

#[test]
fn g_fence_helper_normal_eg_paid_play_and_reaction_replay_before_last_real_undo() {
    let seed = (0..20_000)
        .find(|&seed| {
            let deal =
                setup::deal_cards_from_pool(seed, &[cards::Deck::E, cards::Deck::G], None).unwrap();
            deal.hands[0].contains(&CardId::FenceHelper)
                && deal.hands[1].contains(&CardId::MiniPasture)
        })
        .expect("bounded normal E/G deal for Helper and Mini Pasture");
    let mut game = Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap();
    let initial_food = amount(&game, 0, Good::Food);
    assert_eq!(initial_food, 2);
    assert_eq!(amount(&game, 1, Good::Food), 3);
    place(&mut game, 0, 0, "p5_occupation_or_family_growth");
    let occupation = Command::ChooseCard {
        player: 0,
        card: CardId::FenceHelper,
        cost: CostChoice::Resources,
    };
    until(&mut game, |g| g.legal_actions().contains(&occupation));
    let mut restored = snapshot(&game);
    let receipt = game
        .apply("normal-paid-helper", occupation.clone())
        .unwrap();
    assert_eq!(
        game.apply("normal-paid-helper", occupation.clone())
            .unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("normal-paid-helper", occupation).unwrap(),
        receipt
    );
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(game == restored, "saved normal occupation payment diverged");
    assert_eq!(amount(&game, 0, Good::Food), initial_food - 1);
    let activation = game
        .state
        .card_table
        .activation(CardId::FenceHelper)
        .unwrap()
        .event_id;
    let payments: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| {
            event.actor == 0
                && event.stage == Stage::CardPaymentBody
                && event.card.as_ref().is_some_and(|fact| {
                    fact.card == CardId::FenceHelper && fact.payment == goods(&[(Good::Food, 1)])
                })
        })
        .collect();
    assert_eq!(
        payments.len(),
        1,
        "one successful ordinary occupation payment Body"
    );
    let payment = payments[0].operation.as_ref().unwrap();
    assert_eq!(payment.target, "goods-pay");
    assert_eq!(payment.parent_event_id, Some(activation));
    let plays = game
        .state
        .trace
        .iter()
        .filter(|event| {
            event.actor == 0
                && event.stage == Stage::CardBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.event_id == activation)
                && event.card.as_ref().is_some_and(|fact| {
                    fact.card == CardId::FenceHelper
                        && fact.result.is_some()
                        && fact.payment == goods(&[(Good::Food, 1)])
                })
        })
        .count();
    assert_eq!(plays, 1, "one successful physical Helper activation Body");
    for (player, space) in [
        (1, "fishing"),
        (2, "grain_seeds"),
        (3, "clay_pit"),
        (4, "reed_bank"),
    ] {
        place(&mut game, player, 0, space);
        until(&mut game, settled);
    }
    place(&mut game, 0, 1, "p5_wood_4");
    until(&mut game, settled);
    assert_eq!(amount(&game, 0, Good::Wood), 4);
    assert_eq!(amount(&game, 0, Good::Food), 1);
    assert_eq!(
        amount(&game, 1, Good::Food),
        4,
        "the non-starting builder's initial Food3 plus the actual Fishing Food1"
    );
    build_mini(&mut game, 1);
    until(&mut game, |g| helper_offer(g, 0).is_some());
    let timing = game.timing_observation().unwrap();
    let trigger = timing.operation.event_id;
    let key = helper_offer(&game, 0).unwrap();
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::FenceHelper)
        .unwrap();
    let mut restored = snapshot(&game);
    restored.validate().unwrap();
    let before_helper = game.state.clone();
    let choose = Command::ChooseEffect { player: 0, key };
    let receipt = game.apply("normal-helper-claim", choose.clone()).unwrap();
    assert_eq!(
        game.apply("normal-helper-claim", choose.clone()).unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("normal-helper-claim", choose).unwrap(),
        receipt
    );
    let build = fence_choice(&game, 0, Some(4));
    let receipt = game
        .apply("normal-helper-four-fences", build.clone())
        .unwrap();
    assert_eq!(
        game.apply("normal-helper-four-fences", build.clone())
            .unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("normal-helper-four-fences", build).unwrap(),
        receipt
    );
    restored = snapshot(&restored);
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(game == restored, "saved normal fence child diverged");
    assert_eq!(amount(&game, 0, Good::Wood), 0);
    assert_eq!(amount(&game, 0, Good::Food), 0);
    assert_eq!(
        amount(&game, 1, Good::Food),
        3,
        "Food4 minus Mini Pasture's Food2 plus the Helper's actual Food1 transfer"
    );
    assert_eq!(game.state.players[0].farm.fences().len(), 4);
    assert_eq!(game.state.players[1].farm.fences().len(), 4);
    assert!(
        game.state
            .card_table
            .hand(2)
            .unwrap()
            .contains(&CardId::MiniPasture)
    );
    assert_transfer(&game, source, 0, 1, trigger);
    game.validate().unwrap();
    assert_replay(&game);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before_helper,
        "last real Undo did not restore the complete State before the latest actor's Helper choice"
    );
    assert_eq!(amount(&game, 0, Good::Food), 1);
    assert_eq!(amount(&game, 0, Good::Wood), 4);
    assert_eq!(amount(&game, 1, Good::Food), 2);
    assert_eq!(game.state.players[0].farm.fences().len(), 0);
    assert_eq!(game.state.players[1].farm.fences().len(), 4);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::MiniPasture)
    );
    assert!(
        !game
            .state
            .card_table
            .hand(2)
            .unwrap()
            .contains(&CardId::MiniPasture)
    );
    assert_eq!(helper_offer(&game, 0), Some(key));
}
