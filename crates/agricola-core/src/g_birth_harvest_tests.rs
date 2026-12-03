use super::*;

fn birthstone() -> CardId {
    CardId::try_from(108066).unwrap()
}
fn market() -> CardId {
    CardId::try_from(108078).unwrap()
}

#[test]
fn g_birth_harvest_printed_free_costs_points_and_grain_fields() {
    for (card, points, prerequisite) in [
        (birthstone(), 0, cards::Prerequisite::None),
        (market(), 1, cards::Prerequisite::GrainFields { minimum: 3 }),
    ] {
        let d = cards::card(card).unwrap();
        assert_eq!(
            d.cost,
            cards::CardCost::Resources {
                goods: Inventory::new()
            }
        );
        assert_eq!(d.printed_points, points);
        assert_eq!(d.prerequisite, prerequisite);
        assert_eq!(d.play_disposition, cards::PlayDisposition::Keep);
    }
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("g-birth-harvest-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..220 {
        if stop(game) {
            return;
        }
        let command = if let Some(t) = game.timing_observation() {
            t.choices
                .iter()
                .find(|c| c.execution == abilities::Execution::Mandatory)
                .map_or(Command::FinishTiming { player: t.player }, |c| {
                    Command::ChooseEffect {
                        player: t.player,
                        key: c.key,
                    }
                })
        } else {
            game.recommend().unwrap()
        };
        apply(game, command);
    }
    panic!("bounded G birth/harvest operation");
}

fn activate(game: &mut Game, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, fee),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(
            ready,
            event,
            game.card_farm_facts(0),
            cards::CardPlayTiming::Ordinary,
        )
        .unwrap();
}

fn growth_fixture(active: bool, twins: bool) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.round = 6;
    game.state.players[0].inventory = goods(&[(Good::Stone, 3), (Good::Food, 20)]);
    let mut hand = vec![birthstone()];
    if twins {
        hand.push(CardId::MotherOfTwins);
    }
    game.state.card_table = CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
    for _ in 2..4 {
        let cell = game.state.players[0].farm.legal_room_cells()[0];
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Build {
                rooms: vec![cell],
                stables: vec![],
            })
            .unwrap()
            .0;
    }
    if active {
        activate(&mut game, birthstone());
    }
    if twins {
        activate(&mut game, CardId::MotherOfTwins);
    }
    game
}

fn begin_growth(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    until(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    apply(game, Command::ChooseFamilyGrowth { player: 0 });
}

fn choice(game: &Game, card: CardId) -> Option<rule_actions::TimingChoice> {
    game.timing_observation()?
        .choices
        .into_iter()
        .find(|c| c.source_card == card)
}

fn pay_birthstone(game: &mut Game, amount: u32) {
    let key = choice(game, birthstone()).unwrap().key;
    apply(
        game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Stone, amount)]),
                goods: Inventory::new(),
            },
        },
    );
}

#[test]
fn g_birth_harvest_birthstone_caps_actual_twins_payment_and_preserves_save_retry_undo() {
    let mut game = growth_fixture(true, true);
    let before = game.state.clone();
    begin_growth(&mut game);
    until(&mut game, |g| choice(g, CardId::MotherOfTwins).is_some());
    let key = choice(&game, CardId::MotherOfTwins).unwrap().key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| choice(g, birthstone()).is_some());
    let offered = choice(&game, birthstone()).unwrap();
    assert_eq!(
        offered.effect,
        rule_actions::TimingEffect::PayForPoints {
            good: Good::Stone,
            cost_per_point: std::num::NonZeroU32::MIN,
            maximum: 2
        }
    );
    assert_eq!(game.state.players[0].workers.len(), 4);
    let invalid = Command::ChooseEffectOption {
        player: 0,
        key: offered.key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Stone, 3)]),
            goods: Inventory::new(),
        },
    };
    let unchanged = game.clone();
    assert!(game.apply("too-many-birthstones", invalid).is_err());
    assert_eq!(game, unchanged);
    let command = Command::ChooseEffectOption {
        player: 0,
        key: offered.key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Stone, 2)]),
            goods: Inventory::new(),
        },
    };
    let receipt = game.apply("twin-birthstone", command.clone()).unwrap();
    assert_eq!(game.apply("twin-birthstone", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Stone], 1);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        2
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_birth_harvest_birthstone_on_play_catches_actual_birth_after_newborn_status_ends() {
    let mut game = growth_fixture(false, false);
    begin_growth(&mut game);
    until(&mut game, |g| {
        g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
            && g.state.current_player == Some(0)
    });
    // Adoption changes newborn status, while the completed birth remains real.
    game.state.players[0].newborns.clear();
    game.state.round_context.work_trace_start = game.state.trace.len();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: birthstone(),
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |g| choice(g, birthstone()).is_some());
    assert_eq!(
        choice(&game, birthstone()).unwrap().effect,
        rule_actions::TimingEffect::PayForPoints {
            good: Good::Stone,
            cost_per_point: std::num::NonZeroU32::MIN,
            maximum: 1
        }
    );
    pay_birthstone(&mut game, 1);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Stone], 2);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        1
    );
}

#[test]
fn g_birth_harvest_birthstone_does_not_reward_prior_round_or_unpaid_birth() {
    let mut game = growth_fixture(false, false);
    begin_growth(&mut game);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut game, |g| {
        g.state.round == 7 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
    });
    assert!(game.state.round_context.round_trace_start > 0);
    assert_eq!(game.state.current_player, Some(0));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: birthstone(),
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        0
    );
    let mut game = growth_fixture(true, false);
    game.state.players[0].inventory.remove(&Good::Stone);
    begin_growth(&mut game);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        0
    );
}

fn market_fixture(extra_cards: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Grain, 5), (Good::Food, 20)]);
    let mut hand = vec![market()];
    hand.extend_from_slice(extra_cards);
    game.state.card_table = CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
    for _ in 0..3 {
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
    let plantings = game.state.players[0]
        .farm
        .fields()
        .iter()
        .copied()
        .map(|cell| farm::Planting {
            site: cell.into(),
            crop: farm::Crop::Grain,
        })
        .collect();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Sow { plantings })
        .unwrap()
        .0;
    activate(&mut game, market());
    game
}

fn partial_harvest(game: &mut Game) {
    let field = game
        .operation("harvest-field", Some(game.state.round_context.work_id))
        .unwrap();
    let mut queue = std::collections::VecDeque::new();
    Game::queue_boundary(
        &mut queue,
        Phase::Harvest,
        game.state.round,
        &field,
        Boundary::Start,
    );
    game.queue_player_crop_harvest(
        &mut queue,
        Phase::Harvest,
        game.state.round,
        &field,
        0,
        true,
    )
    .unwrap();
    Game::queue_boundary(
        &mut queue,
        Phase::Harvest,
        game.state.round,
        &field,
        Boundary::End,
    );
    for step in &mut queue {
        step.event.actor = Some(0);
    }
    game.state.lifecycle = queue;
    game.refresh_lifecycle_state();
}

#[test]
fn g_birth_harvest_market_exchanges_once_per_actual_phase_including_two_in_one_round() {
    let mut game = market_fixture(&[]);
    for vegetables in 1..=2 {
        partial_harvest(&mut game);
        until(&mut game, |g| choice(g, market()).is_some());
        let offered = choice(&game, market()).unwrap();
        let command = Command::ChooseEffect {
            player: 0,
            key: offered.key,
        };
        let receipt = game
            .apply(&format!("market-phase-{vegetables}"), command.clone())
            .unwrap();
        assert_eq!(
            game.apply(&format!("market-phase-{vegetables}"), command.clone())
                .unwrap(),
            receipt
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        until(&mut game, |g| g.state.lifecycle.is_empty());
        until(&mut restored, |g| g.state.lifecycle.is_empty());
        assert_eq!(game, restored);
        assert_eq!(
            game.state.players[0].inventory[&Good::Vegetable],
            vegetables
        );
        assert!(
            game.apply(&format!("market-repeat-{vegetables}"), command)
                .is_err()
        );
    }
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 9);
    assert_eq!(game.state.round, 1);
}

#[test]
fn grain_market_exchanges_once_after_almanac_harvest() {
    let mut game = market_fixture(&[CardId::Almanac]);
    game.state.players[0].inventory.insert(Good::Wood, 1);
    game.state.players[0].inventory.insert(Good::Stone, 1);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Almanac,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Almanac,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| choice(game, market()).is_some());
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "harvest-field");
    assert_eq!(timing.boundary, Boundary::End);
    assert!(
        game.state
            .card_table
            .successful_plays()
            .any(|play| play.card == CardId::Almanac
                && play.owner == 0
                && Some(play.event_id) == timing.operation.parent_event_id)
    );
    let field_event = timing.operation.event_id;
    let command = Command::ChooseEffect {
        player: 0,
        key: choice(&game, market()).unwrap().key,
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("almanac-market", command.clone()).unwrap();
    assert_eq!(
        game.apply("almanac-market", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(restored.apply("almanac-market", command).unwrap(), receipt);
    for current in [&mut game, &mut restored] {
        until(current, |game| {
            game.state.lifecycle_trace.iter().any(|event| {
                matches!(
                    &event.result, Some(rounds::LifecycleResult::AbilityConversion { source, .. })
                        if source.card() == market() && source.trigger_event_id == field_event
                )
            })
        });
        assert!(choice(current, market()).is_none());
        until(current, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(
            current.state.players[0].inventory.get(&Good::Vegetable),
            Some(&1)
        );
        assert_eq!(
            current.state.players[0].inventory.get(&Good::Grain),
            Some(&7)
        );
        assert!(
            current
                .state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::Almanac)
        );
        assert_eq!(
            current
                .state
                .lifecycle_trace
                .iter()
                .filter(|event| event.boundary.is_none() && matches!(
                    &event.result, Some(rounds::LifecycleResult::AbilityConversion { source, .. })
                        if source.card() == market() && source.trigger_event_id == field_event
                ))
                .count(),
            1
        );
    }
    assert_eq!(game, restored);
}

#[test]
fn g_birth_harvest_market_requires_positive_own_harvest_even_with_grain_in_stock() {
    let mut game = market_fixture(&[]);
    for _ in 0..3 {
        game.state.players[0].farm.harvest_fields();
    }
    partial_harvest(&mut game);
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 5);
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
}

#[test]
fn g_birth_harvest_normal_eg_birthstone_play_replays_and_undoes_without_inventing_births() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[cards::Deck::E, cards::Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&birthstone())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap();
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    let command = Command::ChooseCard {
        player: 0,
        card: birthstone(),
        cost: CostChoice::Resources,
    };
    let receipt = game.apply("normal-birthstone", command.clone()).unwrap();
    assert_eq!(game.apply("normal-birthstone", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        0
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
