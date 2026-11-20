//! Classic Resource Seller: physical stock advances only from actual receipts.
use super::*;

#[test]
fn resource_seller_classic_definition_is_a_normal_one_player_occupation() {
    let card = CardId::try_from(101310).unwrap();
    let definition = cards::card(card).expect("classic Resource Seller must execute");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(card).min_players, Some(1));
    assert!(CardId::IMPLEMENTED.contains(&card));
    assert_eq!(definition.abilities.len(), 1);
    assert_eq!(
        definition.abilities[0].trigger.target,
        cards::Target::GoodsReceive
    );
    assert_eq!(definition.abilities[0].trigger.boundary, Boundary::After);
    assert_eq!(
        definition.abilities[0].execution,
        abilities::Execution::Mandatory
    );
}

use crate::rule_actions::{EffectOption, TimingChoice};

fn seller() -> CardId {
    CardId::try_from(101310).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    let id = format!("resource-seller-{}", game.ledger.len());
    game.apply(&id, command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn activate(game: &mut Game, player: usize, card: CardId) {
    let occupations = game
        .state
        .card_table
        .owned(player)
        .unwrap()
        .iter()
        .filter(|&&id| cards::metadata(id).kind == cards::CardKind::Occupation)
        .count();
    let fee = u32::from(occupations > 0);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            game.card_play_conditions(player, Some(fee)),
            1,
        )
        .unwrap();
    farm_actions::pay_inventory(
        &mut game.state.players[player].inventory,
        &prepared.quote().pay,
    )
    .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
}
fn fixture(
    extra_own: &[CardId],
    other: &[CardId],
    accumulation: Inventory,
    immediate: Inventory,
) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0].push(seller());
    hands[0].extend_from_slice(extra_own);
    hands[1].extend_from_slice(other);
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, seller());
    for &card in extra_own {
        activate(&mut game, 0, card);
    }
    for &card in other {
        activate(&mut game, 1, card);
    }
    let space = game
        .state
        .spaces
        .iter_mut()
        .find(|space| space.id == "forest")
        .unwrap();
    space.accumulation = accumulation;
    space.immediate = immediate;
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    game
}
fn choice(game: &mut Game, card: CardId) -> Option<TimingChoice> {
    for _ in 0..200 {
        if let Some(choice) = game.timing_observation().and_then(|timing| {
            timing
                .choices
                .into_iter()
                .find(|choice| choice.source_card == card)
        }) {
            return Some(choice);
        }
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return None;
        }
        let actions = game.legal_actions();
        let command = actions
            .iter()
            .find(|command| matches!(command, Command::FinishTiming { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| matches!(command, Command::ChooseEffectOption { .. }))
            })
            .or_else(|| {
                actions.iter().find(|command| {
                    matches!(
                        command,
                        Command::ChooseEffect { .. }
                            | Command::FinishAction { .. }
                            | Command::Advance
                    )
                })
            })
            .cloned()
            .unwrap_or_else(|| panic!("unresolved receipt: {actions:?}"));
        apply(game, command);
    }
    panic!("resource receipt did not resolve");
}
fn options(choice: &TimingChoice) -> BTreeSet<Inventory> {
    assert_eq!(choice.execution, abilities::Execution::Mandatory);
    let effect = serde_json::to_value(&choice.effect).unwrap();
    assert_eq!(effect["kind"], "receive_resource_stock");
    serde_json::from_value(effect["options"].clone()).unwrap()
}
fn receive(key: BoundaryKey, goods: Inventory) -> Command {
    Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::Receive { goods },
    }
}
fn uses(game: &Game) -> u32 {
    let activation = game.state.card_table.activation(seller()).unwrap().event_id;
    game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
        activation_event_id: activation,
    })
}
fn stock(game: &Game) -> Vec<Good> {
    let stock = game
        .card_stock_observations()
        .into_iter()
        .find(|stock| stock.card == seller())
        .unwrap();
    assert_eq!(stock.selection, CardStockSelection::TopFirst);
    stock.goods
}
fn finish(game: &mut Game) {
    for _ in 0..200 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        let actions = game.legal_actions();
        let command = actions
            .iter()
            .find(|command| matches!(command, Command::FinishTiming { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| matches!(command, Command::ChooseEffectOption { .. }))
            })
            .or_else(|| {
                actions.iter().find(|command| {
                    matches!(
                        command,
                        Command::ChooseEffect { .. }
                            | Command::FinishAction { .. }
                            | Command::Advance
                    )
                })
            })
            .cloned()
            .unwrap_or_else(|| panic!("unexpected Seller continuation: {actions:?}"));
        apply(game, command);
    }
    panic!("Seller continuation did not complete");
}
fn receipt_count(game: &Game) -> usize {
    game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result,Some(rounds::LifecycleResult::AbilityReceipt {source,..}) if source.card() == seller())).count()
}

#[test]
fn resource_seller_stock_is_top_first_and_selection_waits_for_atomic_body() {
    let mut game = fixture(&[], &[], goods(&[(Good::Wood, 1)]), Inventory::new());
    assert_eq!(
        stock(&game),
        vec![
            Good::Wood,
            Good::Clay,
            Good::Reed,
            Good::Clay,
            Good::Stone,
            Good::Clay,
            Good::Stone
        ]
    );
    let selected = choice(&mut game, seller()).unwrap();
    assert_eq!(
        options(&selected),
        BTreeSet::from([goods(&[(Good::Wood, 1)])])
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(uses(&game), 0);
    apply(&mut game, receive(selected.key, goods(&[(Good::Wood, 1)])));
    assert_eq!(uses(&game), 0);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    for _ in 0..30 {
        if uses(&game) > 0 {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert_eq!(uses(&game), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    let event=game.state.lifecycle_trace.iter().find(|event|event.boundary.is_none()&&matches!(&event.result,Some(rounds::LifecycleResult::AbilityReceipt{source,..}) if source.card()==seller())).unwrap();
    let from = serde_json::to_value(&event.result).unwrap()["from"].clone();
    assert_eq!(from["kind"], "card_stock");
    assert_eq!(from["card"], "101310");
    assert_eq!(
        from["activation_event_id"],
        game.state.card_table.activation(seller()).unwrap().event_id
    );
    finish(&mut game);
    assert_eq!(receipt_count(&game), 1);
    assert_eq!(
        stock(&game),
        vec![
            Good::Clay,
            Good::Reed,
            Good::Clay,
            Good::Stone,
            Good::Clay,
            Good::Stone
        ]
    );
}
#[test]
fn resource_seller_simultaneous_wood_clay_allows_only_reachable_prefixes() {
    let mut game = fixture(
        &[],
        &[],
        goods(&[(Good::Wood, 1), (Good::Clay, 1)]),
        Inventory::new(),
    );
    let selected = choice(&mut game, seller()).unwrap();
    assert_eq!(
        options(&selected),
        BTreeSet::from([
            goods(&[(Good::Wood, 1)]),
            goods(&[(Good::Wood, 1), (Good::Clay, 1)])
        ])
    );
    for invalid in [
        goods(&[(Good::Clay, 1)]),
        goods(&[(Good::Wood, 2)]),
        Inventory::new(),
    ] {
        let before = game.clone();
        assert!(
            game.apply("invalid-seller-prefix", receive(selected.key, invalid))
                .is_err()
        );
        assert_eq!(game, before);
    }
    apply(
        &mut game,
        receive(selected.key, goods(&[(Good::Wood, 1), (Good::Clay, 1)])),
    );
    finish(&mut game);
    assert_eq!(uses(&game), 2);
    assert_eq!(stock(&game)[0], Good::Reed);
}
#[test]
fn resource_seller_each_received_unit_is_used_once_and_its_own_receipt_never_retriggers() {
    let mut game = fixture(
        &[],
        &[],
        goods(&[
            (Good::Wood, 1),
            (Good::Clay, 1),
            (Good::Reed, 1),
            (Good::Stone, 1),
        ]),
        Inventory::new(),
    );
    let selected = choice(&mut game, seller()).unwrap();
    assert_eq!(
        options(&selected),
        BTreeSet::from([
            goods(&[(Good::Wood, 1)]),
            goods(&[(Good::Wood, 1), (Good::Clay, 1)]),
            goods(&[(Good::Wood, 1), (Good::Clay, 1), (Good::Reed, 1)])
        ])
    );
    apply(
        &mut game,
        receive(
            selected.key,
            goods(&[(Good::Wood, 1), (Good::Clay, 1), (Good::Reed, 1)]),
        ),
    );
    finish(&mut game);
    assert_eq!(uses(&game), 3);
    assert_eq!(stock(&game)[0], Good::Clay);
    assert_eq!(receipt_count(&game), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&2));
}
#[test]
fn resource_seller_all_seven_markers_can_be_received_and_exhaustion_is_activation_bound() {
    let original = goods(&[
        (Good::Wood, 1),
        (Good::Clay, 3),
        (Good::Reed, 1),
        (Good::Stone, 2),
    ]);
    let mut game = fixture(&[], &[], original.clone(), Inventory::new());
    let selected = choice(&mut game, seller()).unwrap();
    assert!(options(&selected).contains(&original));
    apply(&mut game, receive(selected.key, original));
    finish(&mut game);
    assert_eq!(uses(&game), 7);
    assert!(stock(&game).is_empty());
    assert_eq!(receipt_count(&game), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&6));
    let original_activation = game.state.card_table.activation(seller()).unwrap().event_id;
    assert!(
        serde_json::to_value(&game.state.source_ability_uses)
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .any(
                |usage| usage["use_key"]["activation_event_id"] == original_activation
                    && usage["count"] == 7
            )
    );
}
#[test]
fn resource_seller_zero_or_nonbuilding_receipts_do_not_move_stock() {
    for original in [
        goods(&[(Good::Wood, 0)]),
        goods(&[(Good::Food, 2), (Good::Grain, 1), (Good::Vegetable, 1)]),
        goods(&[(Good::Clay, 1)]),
    ] {
        let mut game = fixture(&[], &[], original, Inventory::new());
        assert!(choice(&mut game, seller()).is_none());
        assert_eq!(uses(&game), 0);
        assert_eq!(stock(&game)[0], Good::Wood);
    }
}
#[test]
fn resource_seller_original_base_bundles_create_one_combined_window() {
    let mut game = fixture(
        &[],
        &[],
        goods(&[(Good::Wood, 1)]),
        goods(&[(Good::Clay, 1), (Good::Reed, 1), (Good::Stone, 1)]),
    );
    let selected = choice(&mut game, seller()).unwrap();
    assert_eq!(
        options(&selected),
        BTreeSet::from([
            goods(&[(Good::Wood, 1)]),
            goods(&[(Good::Wood, 1), (Good::Clay, 1)]),
            goods(&[(Good::Wood, 1), (Good::Clay, 1), (Good::Reed, 1)])
        ])
    );
    apply(&mut game, receive(selected.key, goods(&[(Good::Wood, 1)])));
    finish(&mut game);
    assert_eq!(uses(&game), 1);
    assert_eq!(receipt_count(&game), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
}
#[test]
fn resource_seller_original_receipt_precedes_clay_worker_bonus() {
    let mut game = fixture(
        &[CardId::ClayWorker],
        &[],
        goods(&[(Good::Wood, 1)]),
        Inventory::new(),
    );
    let original = choice(&mut game, seller()).unwrap();
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), None);
    apply(&mut game, receive(original.key, goods(&[(Good::Wood, 1)])));
    let bonus = choice(&mut game, seller()).unwrap();
    assert_eq!(options(&bonus), BTreeSet::from([goods(&[(Good::Clay, 1)])]));
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
    apply(&mut game, receive(bonus.key, goods(&[(Good::Clay, 1)])));
    finish(&mut game);
    assert_eq!(uses(&game), 2);
    assert_eq!(receipt_count(&game), 2);
}
#[test]
fn resource_seller_buyer_interception_excludes_resource_the_original_actor_never_received() {
    let mut game = fixture(
        &[],
        &[CardId::WoodBuyer],
        goods(&[(Good::Wood, 1)]),
        Inventory::new(),
    );
    let buyer = choice(&mut game, CardId::WoodBuyer).unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 1,
            key: buyer.key,
        },
    );
    finish(&mut game);
    assert_eq!(uses(&game), 0);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(stock(&game)[0], Good::Wood);
}

fn reference_outcomes(stack: &[Good], units: &[Good]) -> BTreeSet<Inventory> {
    fn visit(stack: &[Good], units: Vec<Good>, matched: usize, result: &mut BTreeSet<Inventory>) {
        if units.is_empty() {
            if matched > 0 {
                let mut gained = Inventory::new();
                for &good in &stack[..matched] {
                    *gained.entry(good).or_default() += 1;
                }
                result.insert(gained);
            }
            return;
        }
        for index in 0..units.len() {
            let mut remaining = units.clone();
            let good = remaining.remove(index);
            let next = matched + usize::from(stack.get(matched) == Some(&good));
            visit(stack, remaining, next, result);
        }
    }
    let mut result = BTreeSet::new();
    visit(stack, units.to_vec(), 0, &mut result);
    result
}
#[test]
fn resource_seller_prefixes_match_independent_actual_receipt_permutations() {
    let cases: &[&[Good]] = &[
        &[Good::Wood],
        &[Good::Wood, Good::Clay],
        &[Good::Wood, Good::Clay, Good::Reed, Good::Stone],
        &[
            Good::Wood,
            Good::Clay,
            Good::Reed,
            Good::Clay,
            Good::Stone,
            Good::Clay,
            Good::Stone,
        ],
        &[Good::Clay, Good::Reed, Good::Stone],
        &[Good::Wood, Good::Wood, Good::Clay],
    ];
    for units in cases {
        let mut received = Inventory::new();
        for &good in *units {
            *received.entry(good).or_default() += 1;
        }
        for position in [0, 1, 2, 3, 6, 7] {
            let actual: BTreeSet<_> = crate::resource_seller::choices(
                &crate::resource_seller::TOP_FIRST,
                position,
                &received,
            )
            .into_iter()
            .collect();
            let expected = reference_outcomes(
                &crate::resource_seller::TOP_FIRST[position as usize..],
                units,
            );
            assert_eq!(actual, expected, "units={units:?}, position={position}");
        }
    }
    assert_eq!(
        crate::resource_seller::choices(
            &crate::resource_seller::TOP_FIRST,
            0,
            &goods(&[(Good::Wood, u32::MAX)])
        ),
        vec![goods(&[(Good::Wood, 1)])]
    );
}
#[test]
fn resource_seller_retained_basket_wood_does_not_count_as_a_receipt() {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![seller(), CardId::Basket];
    game.state.card_table = CardTable::new(hands).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "reed_bank".into(),
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), Some(&1));
    activate(&mut game, 0, seller());
    activate(&mut game, 0, CardId::Basket);
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), None);
    game.state.current_player = Some(0);
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "forest")
        .unwrap()
        .accumulation = goods(&[(Good::Wood, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "forest".into(),
        },
    );
    let basket = choice(&mut game, CardId::Basket).unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: basket.key,
        },
    );
    assert!(choice(&mut game, seller()).is_none());
    assert_eq!(uses(&game), 0);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|space| space.id == "forest")
            .unwrap()
            .accumulation
            .get(&Good::Wood),
        Some(&2)
    );
}
#[test]
fn resource_seller_pieceworker_extra_is_a_later_independent_receipt() {
    let mut game = fixture(
        &[CardId::Pieceworker],
        &[],
        goods(&[(Good::Wood, 1), (Good::Clay, 1)]),
        Inventory::new(),
    );
    let purchase = choice(&mut game, CardId::Pieceworker).unwrap();
    let buy = Command::ChooseEffectOption {
        player: 0,
        key: purchase.key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 1)]),
            goods: goods(&[(Good::Clay, 1)]),
        },
    };
    assert!(game.legal_actions().contains(&buy));
    apply(&mut game, buy);
    let original = choice(&mut game, seller()).unwrap();
    assert_eq!(
        options(&original),
        BTreeSet::from([
            goods(&[(Good::Wood, 1)]),
            goods(&[(Good::Wood, 1), (Good::Clay, 1)])
        ])
    );
    apply(&mut game, receive(original.key, goods(&[(Good::Wood, 1)])));
    let extra = choice(&mut game, seller()).unwrap();
    assert_eq!(options(&extra), BTreeSet::from([goods(&[(Good::Clay, 1)])]));
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&2));
    apply(&mut game, receive(extra.key, goods(&[(Good::Clay, 1)])));
    finish(&mut game);
    assert_eq!(uses(&game), 2);
    assert_eq!(receipt_count(&game), 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&3));
}
#[test]
fn resource_seller_body_rejects_a_changed_stock_position_without_partial_receipt() {
    let mut game = fixture(&[], &[], goods(&[(Good::Wood, 1)]), Inventory::new());
    let selected = choice(&mut game, seller()).unwrap();
    apply(&mut game, receive(selected.key, goods(&[(Good::Wood, 1)])));
    for _ in 0..30 {
        if game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::ReceiveResourceStock { .. }
                )
        }) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(
        game.state
            .lifecycle
            .front()
            .is_some_and(|step| step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::ReceiveResourceStock { .. }
                ))
    );
    let ready = game.clone();
    let mut lost_source = ready.clone();
    lost_source.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before_lost_source = lost_source.clone();
    assert!(
        lost_source
            .apply("lost-seller-source-body", Command::Advance)
            .is_err()
    );
    assert_eq!(lost_source, before_lost_source);
    assert_eq!(
        lost_source.state.players[0].inventory.get(&Good::Wood),
        Some(&1)
    );

    let mut overflow = ready;
    overflow.state.players[0]
        .inventory
        .insert(Good::Wood, u32::MAX);
    let before_overflow = overflow.clone();
    assert!(
        overflow
            .apply("overflow-seller-body", Command::Advance)
            .is_err()
    );
    assert_eq!(overflow, before_overflow);
    assert_eq!(uses(&overflow), 0);
    assert_eq!(
        overflow.state.players[0].inventory.get(&Good::Wood),
        Some(&u32::MAX)
    );

    let activation = game.state.card_table.activation(seller()).unwrap().event_id;
    game.record_source_use(
        crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation,
        },
        None,
    )
    .unwrap();
    let before = game.clone();
    assert!(game.apply("stale-seller-body", Command::Advance).is_err());
    assert_eq!(game, before);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
}
#[test]
fn resource_seller_scheduled_round_start_resource_uses_the_same_actual_receipt_path() {
    let mut game = fixture(
        &[CardId::WoodCollector],
        &[],
        Inventory::new(),
        Inventory::new(),
    );
    finish(&mut game);
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    apply(&mut game, Command::Advance);
    let scheduled = choice(&mut game, seller()).unwrap();
    assert_eq!(game.state.round, 2);
    assert_eq!(
        options(&scheduled),
        BTreeSet::from([goods(&[(Good::Wood, 1)])])
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    apply(&mut game, receive(scheduled.key, goods(&[(Good::Wood, 1)])));
    finish(&mut game);
    assert_eq!(uses(&game), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
}

fn normal_turn(game: &Game) -> bool {
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.current_player == Some(0)
}
fn normal_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..250 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            [
                "p5_wood_4",
                "p5_clay_3",
                "reed_bank",
                "clay_pit",
                "fishing",
                "day_laborer",
                "grain_seeds",
                "p5_reed_stone_wood",
            ]
            .iter()
            .find_map(|id| {
                actions
                    .iter()
                    .find(|command| matches!(command,Command::Place{space,..} if space==id))
            })
            .cloned()
        } else {
            actions
                .iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::FinishAction { .. }
                            | Command::FinishTiming { .. }
                            | Command::Advance
                    )
                })
                .cloned()
        }
        .unwrap_or_else(|| panic!("normal Seller route blocked: {actions:?}"));
        apply(game, command);
    }
    panic!("normal Seller boundary missing");
}
#[test]
fn resource_seller_normal_k_deal_save_retry_undo_and_semantic_public_record() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&seller())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    assert!(game.state.card_table.hand(0).unwrap().contains(&seller()));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    normal_until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    let play = game
        .card_choices_for_card_at(0, "occupation", seller())
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play);
    finish(&mut game);
    normal_until(&mut game, normal_turn);
    let before = game.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "forest".into(),
        },
    );
    let selected = choice(&mut game, seller()).unwrap();
    assert_eq!(uses(&game), 0);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = receive(selected.key, goods(&[(Good::Wood, 1)]));
    let accepted = game.apply("normal-seller-stock", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-seller-stock", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    restored.apply("normal-seller-stock", command).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(uses(&game), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&4));
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "semantic public replay preserves actual stock receipt"
    );
    assert_eq!(replay.record(), record);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before.state);
    assert_eq!(restored.record(), before.record());
    restored.validate().unwrap();
    assert_eq!(uses(&restored), 0);
    assert_eq!(stock(&restored)[0], Good::Wood);
    assert!(restored.record().replay().unwrap().game().state == restored.state);
}

#[test]
fn resource_seller_surviving_immediate_bundle_triggers_after_all_accumulation_is_bought() {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![seller()];
    hands[1] = vec![CardId::ReedBuyer];
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, seller());
    activate(&mut game, 1, CardId::ReedBuyer);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_reed_stone_wood".into(),
        },
    );
    let buyer = choice(&mut game, CardId::ReedBuyer).unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 1,
            key: buyer.key,
        },
    );
    let selected = choice(&mut game, seller()).unwrap();
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), None);
    assert_eq!(game.state.players[1].inventory.get(&Good::Reed), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
    assert_eq!(
        options(&selected),
        BTreeSet::from([goods(&[(Good::Wood, 1)])])
    );
    assert_eq!(uses(&game), 0);
    apply(&mut game, receive(selected.key, goods(&[(Good::Wood, 1)])));
    finish(&mut game);
    assert_eq!(uses(&game), 1);
    assert_eq!(receipt_count(&game), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), None);
    assert_eq!(stock(&game)[0], Good::Clay);
}

#[test]
fn resource_seller_buyers_own_received_resource_triggers_with_buyer_cause() {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[1] = vec![seller(), CardId::WoodBuyer];
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 1, seller());
    activate(&mut game, 1, CardId::WoodBuyer);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    let buyer = choice(&mut game, CardId::WoodBuyer).unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 1,
            key: buyer.key,
        },
    );
    let selected = choice(&mut game, seller()).unwrap();
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 1);
    assert_eq!(timing.operation.target, "goods-receive");
    assert_eq!(timing.boundary, Boundary::After);
    let purchased_receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary.is_none() && event.operation.event_id == timing.operation.event_id
        })
        .unwrap();
    assert!(matches!(&purchased_receipt.result,
        Some(rounds::LifecycleResult::AbilityReceipt { source, goods: received, .. })
            if source.card() == CardId::WoodBuyer && received == &goods(&[(Good::Wood, 1)])));
    assert_eq!(purchased_receipt.actor, Some(1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(
        options(&selected),
        BTreeSet::from([goods(&[(Good::Wood, 1)])])
    );
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key: selected.key,
            option: EffectOption::Receive {
                goods: goods(&[(Good::Wood, 1)]),
            },
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&2));
    assert_eq!(uses(&game), 1);
    assert_eq!(receipt_count(&game), 1);
    assert_eq!(stock(&game)[0], Good::Clay);
}

#[test]
fn resource_seller_actual_receipt_survives_during_conversion_without_counting_its_output() {
    let mut game = fixture(
        &[CardId::DockWorker],
        &[],
        goods(&[(Good::Wood, 3)]),
        Inventory::new(),
    );
    let conversion = Command::ConvertCard {
        player: 0,
        card: CardId::DockWorker,
        recipe_index: 0,
        units: 1,
    };
    let original_received = |game: &Game| {
        game.state.trace.iter().any(|event| {
            event.actor == 0
                && event.stage == Stage::GoodsReceiveBody
                && event
                    .goods
                    .iter()
                    .any(|bundle| bundle.base && bundle.goods == goods(&[(Good::Wood, 3)]))
        })
    };
    for _ in 0..100 {
        if original_received(&game)
            && uses(&game) == 0
            && game.legal_actions().contains(&conversion)
        {
            break;
        }
        let actions = game.legal_actions();
        let next = actions
            .iter()
            .find(|command| matches!(command, Command::FinishTiming { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| matches!(command, Command::Advance))
            })
            .unwrap_or_else(|| panic!("receipt During conversion unavailable: {actions:?}"))
            .clone();
        apply(&mut game, next);
    }
    assert!(original_received(&game));
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
    assert_eq!(uses(&game), 0);
    assert!(game.legal_actions().contains(&conversion));
    apply(&mut game, conversion);
    let selected = choice(&mut game, seller()).unwrap();
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
    assert_eq!(
        options(&selected),
        BTreeSet::from([goods(&[(Good::Wood, 1)])])
    );
    apply(&mut game, receive(selected.key, goods(&[(Good::Wood, 1)])));
    finish(&mut game);
    assert_eq!(uses(&game), 1);
    assert_eq!(receipt_count(&game), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
    assert_eq!(stock(&game)[0], Good::Clay);
}
