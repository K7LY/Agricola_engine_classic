use super::*;
use crate::farm::{CellId, FarmPlan};
use crate::occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease};

#[track_caller]
fn apply(game: &mut Game, command: Command) {
    let summary = format!("{command:?}");
    game.apply(&format!("g-basic-{}", game.ledger.len()), command)
        .unwrap_or_else(|error| panic!("{summary}: {error}"));
}

fn progress(game: &mut Game) {
    let command = game.timing_observation().map_or_else(
        || {
            let legal = game.legal_actions();
            [
                "day_laborer",
                "fishing",
                "reed_bank",
                "clay_pit",
                "p5_wood_4",
                "p5_clay_3",
                "forest",
                "p5_reed_stone_wood",
            ]
            .into_iter()
            .find_map(|space| {
                legal.iter().find(|command| {
                    matches!(command,
                    Command::Place { space: actual, .. } if actual == space)
                })
            })
            .cloned()
            .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
        },
        |timing| {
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
        },
    );
    apply(game, command);
}

#[track_caller]
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..500 {
        if ready(game) {
            return;
        }
        progress(game);
    }
    panic!(
        "expected G boundary: round {}, phase {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|p| p.stage)
    );
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let plan = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            cards::CostChoice::Resources,
            game.card_play_conditions(player, Some(0)),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(player);
    game.state
        .card_table
        .commit_play_with_farm(plan, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}

fn focused(card: CardId, inventory: Inventory) -> Game {
    let mut game = Game::new(431, 0).unwrap();
    game.state.card_table = CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
    game.state.players[0].inventory = inventory;
    activate(&mut game, 0, card);
    game
}

fn convert(card: CardId, recipe_index: usize, units: u32) -> Command {
    Command::ConvertCard {
        player: 0,
        card,
        recipe_index,
        units,
    }
}

#[test]
fn g_occupation_basics_register_the_two_source_backed_occupations() {
    for (card, raw, minimum) in [
        (CardId::SeedMaster, 108049, 1),
        (CardId::VillageFarmer, 108058, 3),
    ] {
        assert_eq!(CardId::try_from(raw).unwrap(), card);
        assert!(
            CardId::IMPLEMENTED.contains(&card),
            "{raw}: executable registration missing"
        );
        let definition = cards::card(card).expect("the source-backed occupation executes");
        assert_eq!(definition.kind, cards::CardKind::Occupation);
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(cards::metadata(card).min_players, Some(minimum));
    }
}

#[test]
fn g_seed_master_defines_two_unlimited_personal_inventory_recipes() {
    let definition = cards::card(CardId::SeedMaster).expect("Seed Master executes");
    assert_eq!(definition.conversions.len(), 2);
    for (recipe, input, output) in [
        (
            &definition.conversions[0],
            goods(&[(Good::Grain, 1), (Good::Food, 1)]),
            goods(&[(Good::Vegetable, 1)]),
        ),
        (
            &definition.conversions[1],
            goods(&[(Good::Vegetable, 1)]),
            goods(&[(Good::Grain, 1)]),
        ),
    ] {
        assert_eq!(recipe.input_per_unit, input);
        assert_eq!(recipe.output_per_unit, output);
        assert_eq!(recipe.limit, cards::Limit::None);
        assert_eq!(recipe.condition, cards::ConversionCondition::Always);
        assert_eq!(recipe.bonus_points_per_unit, 0);
    }
}

#[test]
fn g_seed_master_focused_conversion_debits_both_inputs_and_reverses_without_food() {
    let mut game = focused(
        CardId::SeedMaster,
        goods(&[(Good::Grain, 3), (Good::Food, 2)]),
    );
    let command = convert(CardId::SeedMaster, 0, 2);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("seed-forward", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("seed-forward", command.clone()).unwrap(),
        accepted
    );
    assert!(game == once, "retry changed the complete conversion state");
    assert_eq!(saved.apply("seed-forward", command).unwrap(), accepted);
    until(&mut game, settled);
    until(&mut saved, settled);
    assert!(game == saved, "restored multi-input conversion diverged");
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Grain, 1), (Good::Vegetable, 2)])
    );
    apply(&mut game, convert(CardId::SeedMaster, 1, 2));
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 3)]));
}

#[test]
fn g_seed_master_focused_forward_requires_food_and_source_loss_removes_access() {
    let mut game = focused(CardId::SeedMaster, goods(&[(Good::Grain, 1)]));
    let before = game.clone();
    assert!(
        game.apply("unaffordable-seed", convert(CardId::SeedMaster, 0, 1))
            .is_err()
    );
    assert!(
        game == before,
        "unaffordable conversion changed the complete game"
    );
    game.state.players[0].inventory = goods(&[(Good::Vegetable, 1)]);
    assert!(
        game.card_conversion_quote(0, CardId::SeedMaster, 1, 1)
            .is_ok()
    );
    let source = game
        .state
        .card_table
        .physical_rule_source(0, CardId::SeedMaster)
        .unwrap();
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, source.card, source.activation_event_id, cause)
        .unwrap();
    assert!(
        game.card_conversion_quote(0, CardId::SeedMaster, 1, 1)
            .is_err()
    );
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Vegetable, 1)])
    );
}

#[test]
fn g_seed_master_focused_borrowed_recipe_uses_only_the_borrower_inventory() {
    let mut game = Game::new(431, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![CardId::SeedMaster],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 2, CardId::SeedMaster);
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game
                .state
                .card_table
                .physical_rule_source(2, CardId::SeedMaster)
                .unwrap(),
            event_id: game.allocate_id().unwrap(),
        },
        expiry: LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 0,
        },
    };
    // This focused fixture isolates borrowed inventory from the physical owner's stock.
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Grain, 1), (Good::Food, 1)]);
    game.state.players[2].inventory =
        goods(&[(Good::Grain, 5), (Good::Food, 9), (Good::Vegetable, 4)]);
    let owner_stock = game.state.players[2].inventory.clone();
    apply(&mut game, convert(CardId::SeedMaster, 0, 1));
    until(&mut game, settled);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Vegetable, 1)])
    );
    assert!(
        game.state.players[2].inventory == owner_stock,
        "borrowed conversion changed physical owner stock"
    );
    let cause = game.allocate_id().unwrap();
    let source = lease.source.copied;
    game.state
        .card_table
        .deactivate_occupation(source.owner, source.card, source.activation_event_id, cause)
        .unwrap();
    assert!(
        game.card_conversion_quote(0, CardId::SeedMaster, 1, 1)
            .is_err()
    );
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Vegetable, 1)])
    );
}

#[test]
fn g_village_farmer_gives_the_existing_remaining_future_round_wood_tiers() {
    for (round, wood) in [
        (1, 4),
        (5, 4),
        (6, 3),
        (8, 3),
        (9, 2),
        (11, 2),
        (12, 1),
        (13, 1),
    ] {
        assert_eq!(
            cards::on_play(CardId::VillageFarmer, round).unwrap(),
            vec![cards::Effect::Receive {
                source: CardId::VillageFarmer,
                goods: goods(&[(Good::Wood, wood)]),
            }]
        );
    }
    assert!(
        cards::on_play(CardId::VillageFarmer, 14)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn g_village_farmer_awards_every_tied_physical_field_leader_excluding_card_fields() {
    let mut farms = vec![Farm::new(); PLAYER_COUNT];
    for (player, count) in [(0, 1), (1, 2), (2, 2)] {
        farms[player] = farms[player]
            .plan(FarmPlan::Plow {
                cells: [(2, 0), (3, 0)]
                    .into_iter()
                    .take(count)
                    .map(|(x, y)| CellId::new(x, y).unwrap())
                    .collect(),
                source: ploughs::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
    }
    let inventories = std::array::from_fn::<_, PLAYER_COUNT, _>(|_| Inventory::new());
    let owned = [
        vec![CardId::VillageFarmer, CardId::Beanfield],
        vec![],
        vec![],
        vec![],
        vec![],
    ];
    let players: Vec<_> = (0..PLAYER_COUNT)
        .map(|player| cards::ScorePlayerContext {
            hand_size: 0,
            family_members: 2,
            external_crops: Inventory::new(),
            worked_people_in_round14: 0,
            goods_harvested_in_round14: 0,
            mastermind_bonus_icon_plays: 0,
            farm: &farms[player],
            inventory: &inventories[player],
            housing: &[],
            owned_cards: &owned[player],
            played_cards: &[],
        })
        .collect();
    let context = cards::ScoreContext {
        players: &players,
        card_animal_states: &[],
    };
    for (player, expected) in [(0, 1), (1, 3), (2, 3), (3, 0), (4, 0)] {
        let score = cards::evaluate_end_score(
            &context,
            player,
            cards::BaseScore {
                farm: farms[player].score(&inventories[player]),
                family: 6,
                begging: 0,
                animals: 0,
            },
        )
        .unwrap();
        assert_eq!(
            score.cards, expected,
            "player {player}: physical fields determine the global award"
        );
    }
}

#[test]
fn g_village_farmer_all_zero_tie_is_global_and_deactivation_removes_the_provider() {
    let mut game = focused(CardId::VillageFarmer, Inventory::new());
    assert!(
        game.calculate_outcome()
            .scores
            .iter()
            .all(|score| score.cards == 3)
    );
    let source = game
        .state
        .card_table
        .physical_rule_source(0, CardId::VillageFarmer)
        .unwrap();
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, source.card, source.activation_event_id, cause)
        .unwrap();
    assert!(
        game.calculate_outcome()
            .scores
            .iter()
            .all(|score| score.cards == 0)
    );
}

fn stock(game: &Game, player: usize, good: Good) -> u32 {
    game.state.players[player]
        .inventory
        .get(&good)
        .copied()
        .unwrap_or(0)
}

fn ready(game: &Game, round: u8, player: usize) -> bool {
    game.state.round == round
        && game.state.phase == Phase::Work
        && game.state.current_player == Some(player)
        && settled(game)
}

fn paid_occupation(game: &mut Game, player: usize, card: CardId) {
    let food = stock(game, player, Good::Food);
    let command = game.legal_actions().into_iter().find(|command| matches!(command,
        Command::Place { player: actor, space, .. } if *actor == player && space == "p5_occupation_or_family_growth"
    )).expect("real paid occupation placement");
    apply(game, command);
    until(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        game,
        Command::ChooseCard {
            player,
            card,
            cost: cards::CostChoice::Resources,
        },
    );
    until(game, settled);
    assert_eq!(stock(game, player, Good::Food), food - 1);
    assert!(game.state.trace.iter().any(|event| event.actor == player
        && event.stage == Stage::CardBody
        && event.card.as_ref().is_some_and(|fact| fact.card == card
            && fact.result.is_some()
            && fact.payment == goods(&[(Good::Food, 1)]))));
}

fn normal_paid_seed_copy() -> Game {
    static SEED: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let decks = vec![cards::Deck::E, cards::Deck::G, cards::Deck::Cz];
    let seed = *SEED.get_or_init(|| {
        (0..20_000)
            .find(|&seed| {
                let deal = setup::deal_cards_from_pool(
                    seed,
                    &[cards::Deck::E, cards::Deck::G, cards::Deck::Cz],
                    None,
                )
                .unwrap();
                deal.hands[0].contains(&CardId::JackOfAllTrades)
                    && deal.hands[2].contains(&CardId::SeedMaster)
            })
            .expect("bounded real E+G+Cz deal contains Jack0 and Seed Master2")
    });
    let mut game = Game::with_decks(seed, 2, decks).unwrap();
    paid_occupation(&mut game, 2, CardId::SeedMaster);
    until(&mut game, |g| ready(g, 1, 0));
    let grain = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player: 0, space, .. } if space == "grain_seeds")
        })
        .unwrap();
    apply(&mut game, grain);
    until(&mut game, settled);
    until(&mut game, |g| ready(g, 2, 0));
    paid_occupation(&mut game, 0, CardId::JackOfAllTrades);
    until(&mut game, |g| ready(g, 2, 0));
    let food = stock(&game, 0, Good::Food);
    let owner_stock = game.state.players[2].inventory.clone();
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    player: 0,
                    option: rule_actions::EffectOption::BorrowOccupation {
                        owner: 2,
                        card: CardId::SeedMaster
                    },
                    ..
                }
            )
        })
        .expect("exact settled Seed Master borrowing command");
    apply(&mut game, command);
    until(&mut game, settled);
    assert_eq!(stock(&game, 0, Good::Food), food - 1);
    assert_eq!(stock(&game, 0, Good::Grain), 1);
    assert!(
        stock(&game, 0, Good::Food) >= 1,
        "the two paid plays and actual copy leave the forward recipe backed"
    );
    assert!(game.state.players[2].inventory == owner_stock);
    assert_eq!(
        game.state
            .card_table
            .occupation_lease()
            .unwrap()
            .source
            .copied,
        game.state
            .card_table
            .physical_rule_source(2, CardId::SeedMaster)
            .unwrap()
    );
    game
}

fn at_conversion_body(game: &mut Game) {
    until(game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::ConvertCard { .. }
                        | rounds::LifecycleEffect::ConvertCardBatch { .. }
                )
        })
    });
}

fn reject_atomic(game: &mut Game, command: Command, label: &str) {
    let before = game.clone();
    assert!(
        game.apply("g-invalid", command).is_err(),
        "{label}: invalid conversion accepted"
    );
    assert!(
        *game == before,
        "{label}: rejected operation changed the complete game"
    );
}

fn strict_public_replay(game: &Game) {
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "normal G replay changed raw State"
    );
    assert!(
        replay.record() == record,
        "normal G replay changed full record"
    );
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        let mut rebuilt = replay.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        rebuilt.undo_available_for = None;
        rebuilt.undo_barrier_warning = None;
        assert!(
            rebuilt == live,
            "viewer {viewer}: normal G replay changed the full view"
        );
    }
}

#[test]
fn g_seed_master_normal_paid_copy_converts_actual_grain_and_replays_before_terminal_undo() {
    let mut game = normal_paid_seed_copy();
    let before = game.state.clone();
    let owner_stock = game.state.players[2].inventory.clone();
    let command = convert(CardId::SeedMaster, 0, 1);
    assert!(game.legal_actions().contains(&command));
    let receipt = game.apply("g-normal-forward", command.clone()).unwrap();
    let pending = game.clone();
    assert_eq!(game.apply("g-normal-forward", command).unwrap(), receipt);
    assert!(
        game == pending,
        "normal conversion retry changed the complete game"
    );
    at_conversion_body(&mut game);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    until(&mut game, settled);
    until(&mut saved, settled);
    assert!(game == saved, "saved actual conversion Body diverged");
    assert_eq!(stock(&game, 0, Good::Grain), 0);
    assert_eq!(stock(&game, 0, Good::Vegetable), 1);
    assert_eq!(
        stock(&game, 0, Good::Food),
        before.players[0].inventory[&Good::Food] - 1
    );
    assert!(game.state.players[2].inventory == owner_stock);
    assert!(game.state.players[0].workers == before.players[0].workers);
    assert!(game.state.trace == before.trace);
    strict_public_replay(&game);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "conversion Undo did not restore the actual paid copy"
    );
}

#[test]
fn g_seed_master_real_pending_copy_rejects_stale_sources_wrong_user_and_lost_backing() {
    let mut pending = normal_paid_seed_copy();
    let lease = pending.state.card_table.occupation_lease().unwrap();
    apply(&mut pending, convert(CardId::SeedMaster, 0, 1));
    at_conversion_body(&mut pending);
    let rounds::LifecycleEffect::ConvertCard { source, .. } =
        pending.state.lifecycle.front().unwrap().effect
    else {
        panic!("actual pending single-card conversion Body required")
    };
    assert_eq!(
        source,
        mooch::ConversionSource::Owned {
            source: lease.rule_source()
        }
    );
    for fault in [
        "expired",
        "renewed",
        "inactive copied source",
        "inactive Jack",
        "wrong user",
        "missing Food",
        "missing Grain",
    ] {
        let mut stale = pending.clone();
        // Each adversarial branch retains the real paid copy's prepared conversion Body.
        match fault {
            "expired" => {
                stale.state.card_table.expire_occupation_lease(lease.expiry);
            }
            "renewed" => {
                let replacement = OccupationLease {
                    source: BorrowedRuleSource {
                        event_id: stale.allocate_id().unwrap(),
                        ..lease.source
                    },
                    ..lease
                };
                stale
                    .state
                    .card_table
                    .install_occupation_lease(replacement)
                    .unwrap();
            }
            "inactive copied source" | "inactive Jack" => {
                let source = if fault == "inactive Jack" {
                    lease.source.jack
                } else {
                    lease.source.copied
                };
                let cause = stale.allocate_id().unwrap();
                stale
                    .state
                    .card_table
                    .deactivate_occupation(
                        source.owner,
                        source.card,
                        source.activation_event_id,
                        cause,
                    )
                    .unwrap();
            }
            "wrong user" => {
                let rounds::LifecycleEffect::ConvertCard { player, .. } =
                    &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                *player = 1;
            }
            "missing Food" => {
                stale.state.players[0].inventory.remove(&Good::Food);
            }
            _ => {
                stale.state.players[0].inventory.remove(&Good::Grain);
            }
        }
        reject_atomic(&mut stale, Command::Advance, fault);
    }
}

#[test]
fn g_seed_master_simultaneous_batch_cannot_fund_itself_with_its_output() {
    let mut game = focused(
        CardId::SeedMaster,
        goods(&[(Good::Grain, 1), (Good::Food, 1)]),
    );
    let command = Command::ConvertCardBatch {
        player: 0,
        selections: vec![
            conversion_batches::CardConversionSelection {
                card: CardId::SeedMaster,
                recipe_index: 0,
                units: 1,
            },
            conversion_batches::CardConversionSelection {
                card: CardId::SeedMaster,
                recipe_index: 1,
                units: 1,
            },
        ],
    };
    reject_atomic(
        &mut game,
        command,
        "simultaneous output is not existing input",
    );
    apply(&mut game, convert(CardId::SeedMaster, 0, 1));
    until(&mut game, settled);
    apply(&mut game, convert(CardId::SeedMaster, 1, 1));
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
}

#[test]
fn g_village_farmer_borrowing_neither_repeats_wood_nor_duplicates_the_global_award() {
    let mut game = Game::new(431, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![CardId::VillageFarmer],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 2, CardId::VillageFarmer);
    let before = game.calculate_outcome();
    let stock_before: Vec<_> = game
        .state
        .players
        .iter()
        .map(|p| p.inventory.clone())
        .collect();
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game
                .state
                .card_table
                .physical_rule_source(2, CardId::VillageFarmer)
                .unwrap(),
            event_id: game.allocate_id().unwrap(),
        },
        expiry: LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 0,
        },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    assert_eq!(game.calculate_outcome(), before);
    assert!(game.calculate_outcome().scores.iter().all(|s| s.cards == 3));
    assert_eq!(
        game.state
            .players
            .iter()
            .map(|p| p.inventory.clone())
            .collect::<Vec<_>>(),
        stock_before
    );
}

fn plowed(count: usize) -> Farm {
    Farm::new()
        .plan(FarmPlan::Plow {
            cells: [(2, 0), (3, 0), (4, 0)]
                .into_iter()
                .take(count)
                .map(|(x, y)| CellId::new(x, y).unwrap())
                .collect(),
            source: ploughs::PlowSource::Ordinary,
        })
        .unwrap()
        .0
}

fn seed_with_equipment() -> Game {
    let mut game = Game::new(431, 0).unwrap();
    let cards = [
        CardId::SeedMaster,
        CardId::MarketWoman,
        CardId::SeedSeller,
        CardId::Beanfield,
    ];
    game.state.card_table =
        CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
    for card in cards {
        activate(&mut game, 0, card);
    }
    game
}

#[test]
fn g_seed_master_planted_and_card_stored_crops_are_not_personal_inputs() {
    let mut game = seed_with_equipment();
    let cell = CellId::new(2, 0).unwrap();
    game.state.players[0].farm = plowed(1)
        .plan(FarmPlan::Sow {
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
        .rule_source(0, CardId::Beanfield)
        .unwrap();
    game.state.players[0]
        .card_crops
        .sow(source, 0, farm::Crop::Vegetable, 0)
        .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&3)
    );
    assert_eq!(
        game.state.players[0]
            .card_crops
            .goods()
            .get(&Good::Vegetable),
        Some(&2)
    );
    reject_atomic(
        &mut game,
        convert(CardId::SeedMaster, 0, 1),
        "planted Grain is not inventory",
    );
    reject_atomic(
        &mut game,
        convert(CardId::SeedMaster, 1, 1),
        "card-stored Vegetable is not inventory",
    );
}

#[test]
fn g_seed_master_conversion_outputs_do_not_trigger_action_crop_bonuses() {
    let mut game = seed_with_equipment();
    game.state.players[0].inventory = goods(&[(Good::Grain, 1), (Good::Food, 1)]);
    for recipe in [0, 1] {
        apply(&mut game, convert(CardId::SeedMaster, recipe, 1));
        until(&mut game, |g| {
            if let Some(timing) = g.timing_observation() {
                assert!(
                    !timing.choices.iter().any(|choice| matches!(
                        choice.source_card,
                        CardId::MarketWoman | CardId::SeedSeller
                    )),
                    "occupation conversion offered an action-only crop bonus"
                );
            }
            settled(g)
        });
        assert_eq!(
            game.state.players[0].inventory,
            if recipe == 0 {
                goods(&[(Good::Vegetable, 1)])
            } else {
                goods(&[(Good::Grain, 1)])
            }
        );
    }
}

#[test]
fn g_village_farmer_excludes_claimed_field_and_counts_scarecrow_tile_only_once() {
    let mut game = focused(CardId::VillageFarmer, Inventory::new());
    let cell = CellId::new(2, 0).unwrap();
    let claimed = CellId::new(3, 0).unwrap();
    let farm = plowed(2)
        .plan(FarmPlan::SowWithScarecrow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Grain,
            }],
            cell,
            smallholder: false,
        })
        .unwrap()
        .0;
    assert_eq!(farm.planted_crop_stack_count(farm::Crop::Grain), 2);
    game.state.players[0].farm = farm.claim_field(claimed).unwrap();
    game.state.players[1].farm = plowed(2);
    assert_eq!(game.state.players[0].farm.scoring_field_count(), 1);
    let outcome = game.calculate_outcome();
    assert_eq!(outcome.scores[0].cards, 0);
    assert_eq!(outcome.scores[1].cards, 3);
    assert!(outcome.scores[2..].iter().all(|score| score.cards == 0));
}
