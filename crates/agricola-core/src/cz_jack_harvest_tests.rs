use super::*;
use crate::occupation_sources::LeaseExpiry;
use crate::rounds::LifecycleResult;

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("jack-harvest-{}", game.ledger.len()), command)
        .unwrap();
}

fn progress(game: &mut Game) {
    if let Some(timing) = game.timing_observation() {
        let command = timing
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
            );
        apply(game, command);
    } else if let Some(feeding) = game.feeding_observation() {
        apply(
            game,
            Command::Feed {
                player: feeding.player,
                food: feeding.required.min(feeding.available_food),
            },
        );
    } else if let Some(housing) = game.housing_observation() {
        apply(
            game,
            Command::ChooseHousing {
                player: housing.player,
                plan: housing.recommended,
            },
        );
    } else if let Some(breeding) = game.breeding_observation() {
        let command = game
            .breeding_choices(breeding.player)
            .into_iter()
            .next()
            .unwrap();
        apply(game, command);
    } else {
        apply(game, Command::Advance);
    }
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_000 {
        if stop(game) {
            return;
        }
        assert!(
            (4..=5).contains(&game.state.round),
            "required harvest operation was not reached"
        );
        progress(game);
    }
    panic!("required harvest operation was not reached");
}

fn grain_farm() -> Farm {
    let cell = farm::CellId::new(4, 2).unwrap();
    let (farm, _) = Farm::new()
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap();
    farm.plan(farm::FarmPlan::Sow {
        plantings: vec![farm::Planting {
            site: cell.into(),
            crop: farm::Crop::Grain,
        }],
    })
    .unwrap()
    .0
}

fn fixture(card: CardId) -> Game {
    fixture_with(&[card])
}

#[test]
fn cube_cutter_accepts_almanac_field_phase_but_not_manure() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.round = 4;
    game.state.card_table = CardTable::new([
        vec![CardId::CubeCutter, CardId::Almanac, CardId::GrainHarvester],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Stone, 1), (Good::Food, 2)]);
    game.state.players[0].farm = grain_farm();
    for card in [CardId::CubeCutter, CardId::GrainHarvester] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                Some(0),
                4,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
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
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::CubeCutter)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "harvest-field");
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::CubeCutter)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| {
        crate::earned_points::earned_card_points(&g.state.trace, &g.state.lifecycle_trace, 0) == 1
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::Handoff)
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&2));

    let mut manure = Game::new(7, 0).unwrap();
    manure.state.round = 5;
    manure.state.phase = Phase::WorkPhaseComplete;
    manure.state.current_player = None;
    for player in &mut manure.state.players {
        player.workers.fill(Some("forest".into()));
    }
    manure.state.players[0].farm = grain_farm();
    manure.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Food, 2)]);
    manure.state.card_table = CardTable::new([
        vec![CardId::CubeCutter, CardId::Manure],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in [CardId::CubeCutter, CardId::Manure] {
        let mut conditions = manure.card_play_conditions(0, Some(0));
        conditions.farm.total_animals = 2;
        let prepared = manure
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &manure.state.players[0].inventory,
                CostChoice::Resources,
                conditions,
                5,
            )
            .unwrap();
        let event = manure.allocate_id().unwrap();
        manure
            .state
            .card_table
            .commit_play_with_farm(
                prepared,
                event,
                cards::FarmFacts {
                    total_animals: 2,
                    ..Default::default()
                },
                cards::CardPlayTiming::Ordinary,
            )
            .unwrap();
    }
    until(&mut manure, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Manure)
        })
    });
    let timing = manure.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Manure)
        .unwrap()
        .key;
    apply(&mut manure, Command::ChooseEffect { player: 0, key });
    for _ in 0..300 {
        if manure.state.lifecycle_trace.iter().any(|event| {
            event.operation.target == "harvest-field"
                && event.boundary == Some(Boundary::End)
                && event.actor == Some(0)
        }) {
            break;
        }
        assert!(!manure.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::CubeCutter)
        }));
        progress(&mut manure);
    }
    assert!(
        manure
            .state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation.target == "harvest-field"
                && event.boundary == Some(Boundary::End)
                && event.actor == Some(0))
    );
    assert_eq!(
        crate::earned_points::earned_card_points(
            &manure.state.trace,
            &manure.state.lifecycle_trace,
            0
        ),
        0
    );
}

fn fixture_with(copied: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        copied.to_vec(),
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 100), (Good::Grain, 2)]);
        player.workers.fill(Some("forest".into()));
    }
    game.state.players[0].farm = grain_farm();
    for (owner, card) in std::iter::once((0, CardId::JackOfAllTrades))
        .chain(copied.iter().copied().map(|card| (1, card)))
    {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &game.state.players[owner].inventory,
                CostChoice::Resources,
                Some(0),
                4,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game
}

fn copy_in_phase(card: CardId, target: &str, good: Good, gain: u32) {
    let mut game = fixture(card);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == target
                && timing.boundary == Boundary::Before
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        }) || game.state.lifecycle_trace.iter().any(|event| {
            event.operation.target == target && event.boundary == Some(Boundary::Start)
        })
    });
    let timing = game
        .timing_observation()
        .expect("Jack must be offered before the actual harvest subphase starts");
    assert_eq!(timing.operation.target, target);
    assert_eq!(timing.boundary, Boundary::Before);
    let operation = timing.operation.clone();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation { owner: 1, card },
        },
    );
    assert!(game.state.card_table.occupation_lease().is_none());
    assert_eq!(game.state.players[0].inventory[&Good::Food], food);
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_some()
    });
    let lease = game.state.card_table.occupation_lease().unwrap();
    assert_eq!(lease.source.jack.owner, 0);
    assert_eq!(lease.source.copied.owner, 1);
    assert_eq!(lease.source.copied.card, card);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::HarvestPhaseEnd {
            event_id: operation.event_id
        }
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food - 1
    );
    let balance = game.state.players[0]
        .inventory
        .get(&good)
        .copied()
        .unwrap_or(0);
    until(&mut game, |game| {
        game.state.lifecycle_trace.iter().any(|event| {
            matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. })
            if source.source == lease.rule_source())
        })
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&good)
            .copied()
            .unwrap_or(0),
        balance + gain
    );
    assert!(game.state.card_table.owned(1).unwrap().contains(&card));
    assert!(!game.state.card_table.owned(0).unwrap().contains(&card));
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| { event.operation == operation && event.boundary == Some(Boundary::End) })
    );
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(
        game == restored,
        "harvest lease expiry changed across serialization"
    );
}

#[test]
fn cz_jack_harvest_field_real_paid_copy_applies_start_income_and_expires() {
    copy_in_phase(CardId::GrainFarmer, "harvest-field", Good::Food, 1);
}

#[test]
fn cz_jack_harvest_feeding_real_paid_copy_applies_income_and_expires() {
    copy_in_phase(CardId::ServingMaid, "harvest-feeding", Good::Food, 1);
}

#[test]
fn cz_jack_harvest_breeding_real_paid_copy_applies_income_and_expires() {
    copy_in_phase(CardId::Grafter, "harvest-breeding", Good::Grain, 1);
}

fn borrow(game: &mut Game, card: CardId) -> crate::occupation_sources::OccupationLease {
    let timing = game.timing_observation().expect("Jack borrowing window");
    assert_eq!(timing.player, 0);
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .expect("Jack borrowing choice")
        .key;
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation { owner: 1, card },
        },
    );
    assert!(game.state.card_table.occupation_lease().is_none());
    assert_eq!(game.state.players[0].inventory[&Good::Food], food);
    until(game, |game| {
        game.state.card_table.occupation_lease().is_some()
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food - 1
    );
    game.state.card_table.occupation_lease().unwrap()
}

fn has_jack_window(game: &Game, target: &str, boundary: Boundary) -> bool {
    game.timing_observation().is_some_and(|timing| {
        timing.player == 0
            && timing.operation.target == target
            && timing.boundary == boundary
            && timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::JackOfAllTrades)
    })
}

#[test]
fn cz_jack_harvest_start_real_paid_copy_uses_first_field_phase_scope() {
    let mut game = fixture(CardId::PipeSmoker);
    until(&mut game, |game| {
        has_jack_window(game, "harvest", Boundary::Before)
            || game.state.lifecycle_trace.iter().any(|event| {
                event.operation.target == "harvest" && event.boundary == Some(Boundary::Start)
            })
    });
    assert!(
        has_jack_window(&game, "harvest", Boundary::Before),
        "the first harvest phase needs a borrowing prelude before Harvest.Start"
    );
    let field = game
        .state
        .lifecycle
        .iter()
        .map(|step| &step.event.operation)
        .find(|operation| operation.target == "harvest-field")
        .unwrap()
        .clone();
    let lease = borrow(&mut game, CardId::PipeSmoker);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::HarvestPhaseEnd {
            event_id: field.event_id
        }
    );
    until(&mut game, |game| {
        game.state.lifecycle_trace.iter().any(|event| {
            matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. })
                if source.source == lease.rule_source())
        })
    });
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
    assert!(!game.state.players[1].inventory.contains_key(&Good::Wood));
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| { event.operation == field && event.boundary == Some(Boundary::End) })
    );
    assert!(!game.state.lifecycle_trace.iter().any(|event| {
        event.operation.target == "harvest-feeding" && event.boundary == Some(Boundary::Start)
    }));
}

#[test]
fn cz_jack_harvest_end_real_paid_copy_expires_after_the_same_final_window() {
    let mut game = fixture(CardId::Winterer);
    until(&mut game, |game| {
        has_jack_window(game, "harvest", Boundary::End)
            || game.state.lifecycle_trace.iter().any(|event| {
                event.operation.target == "round" && event.boundary == Some(Boundary::End)
            })
    });
    assert!(
        has_jack_window(&game, "harvest", Boundary::End),
        "the final harvest window needs its own borrowing opportunity"
    );
    let harvest_id = game.state.round_context.harvest_id.unwrap();
    let lease = borrow(&mut game, CardId::Winterer);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::HarvestPhaseEnd {
            event_id: harvest_id
        }
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 0
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Winterer)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.event_id, harvest_id);
    assert_eq!(timing.boundary, Boundary::End);
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Winterer)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        game.state.players[0].inventory.get(&Good::Vegetable) == Some(&1)
    });
    assert_eq!(game.state.card_table.occupation_lease(), Some(lease));
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert!(!game.state.lifecycle_trace.iter().any(|event| {
        event.operation.target == "round" && event.boundary == Some(Boundary::End)
    }));
}

#[test]
fn cz_jack_harvest_cube_real_paid_copy_can_spend_the_fresh_crop_when_owner_skips() {
    let mut game = fixture_with(&[CardId::CubeCutter, CardId::Layabout]);
    game.state.players[0].inventory = goods(&[(Good::Food, 1), (Good::Wood, 1)]);
    until(&mut game, |game| {
        has_jack_window(game, "harvest-field", Boundary::Before)
    });
    let lease = borrow(&mut game, CardId::CubeCutter);
    let harvest = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| event.operation.target == "harvest")
        .unwrap()
        .operation
        .clone();
    assert!(!game.harvest_participates(1, &harvest));
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    let conversion = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    until(&mut game, |game| {
        game.legal_actions().contains(&conversion)
            || game.state.lifecycle_trace.iter().any(|event| {
                event.operation.target == "harvest-field" && event.boundary == Some(Boundary::End)
            })
    });
    assert!(
        game.legal_actions().contains(&conversion),
        "borrowed Cube Cutter needs a final field window after the actual grain receipt"
    );
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "harvest-field");
    assert_eq!(timing.boundary, Boundary::During);
    apply(&mut game, conversion);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 0
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::CubeCutter)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::CubeCutter)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0)
            == 1
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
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
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result, Some(LifecycleResult::AbilityConversion { source, bonus_points: 1, .. }) if source.source == lease.rule_source())));
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
}

#[test]
fn cz_jack_work_start_real_paid_copy_binds_the_first_real_actor_turn() {
    let mut game = fixture(CardId::Freemason);
    game.state.starting_player = 2;
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0;
    until(&mut game, |game| {
        game.state.round == 5
            && (has_jack_window(game, "work-phase", Boundary::Before)
                || game.state.lifecycle_trace.iter().any(|event| {
                    event.round == 5
                        && event.operation.target == "work-phase"
                        && event.boundary == Some(Boundary::Start)
                }))
    });
    assert!(
        has_jack_window(&game, "work-phase", Boundary::Before),
        "work-start income needs a borrowing prelude after the round-start lease has ended"
    );
    let lease = borrow(&mut game, CardId::Freemason);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 2
        }
    );
    until(&mut game, |game| {
        game.state.players[0].inventory.get(&Good::Clay) == Some(&2)
    });
    assert!(!game.state.players[1].inventory.contains_key(&Good::Clay));
    until(&mut game, |game| {
        game.state.lifecycle.is_empty() && game.timing_observation().is_none()
    });
    assert_eq!(game.state.current_player, Some(2));
    apply(
        &mut game,
        Command::Place {
            player: 2,
            worker: 0,
            space: "forest".into(),
        },
    );
    let turn = game.state.pending.as_ref().unwrap().work_turn_event_id;
    assert_eq!(
        game.state.card_table.occupation_lease().unwrap().expiry,
        LeaseExpiry::WorkTurnEnd { event_id: turn }
    );
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert_eq!(game.state.current_player, Some(3));
    assert_eq!(game.state.phase, Phase::Work);
}

#[test]
fn cz_jack_harvest_midphase_game_during_copy_keeps_the_real_feeding_scope() {
    let mut game = fixture(CardId::ServingMaid);
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    let feeding = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .clone();
    assert_eq!(feeding.target, "harvest-feeding");
    let key = game
        .during_ability_sources()
        .into_iter()
        .find(|&(player, card, _)| player == 0 && card == CardId::JackOfAllTrades)
        .map(|(_, _, key)| key);
    assert!(
        key.is_some(),
        "Game.During borrowing must inherit the actual feeding operation instead of the virtual operation zero"
    );
    let key = key.unwrap();
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
            Command::ChooseEffectOption {
                player: 0,
                key: actual,
                option: rule_actions::EffectOption::BorrowOccupation {
                    owner: 1,
                    card: CardId::ServingMaid,
                },
            } if *actual == key)
        })
        .expect("the actual feeding decision advertises the selected occupation");
    let food = game.state.players[0].inventory[&Good::Food];
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_some()
    });
    let lease = game.state.card_table.occupation_lease().unwrap();
    assert_eq!(
        lease.expiry,
        LeaseExpiry::HarvestPhaseEnd {
            event_id: feeding.event_id
        }
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1);
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation == feeding && event.boundary == Some(Boundary::End))
    );
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation.target == "harvest-breeding"
                && event.boundary == Some(Boundary::Start))
    );
}

#[test]
fn cz_jack_harvest_feeding_order_uses_the_real_paid_before_copy() {
    let mut game = fixture(CardId::Slaughterman);
    until(&mut game, |game| {
        has_jack_window(game, "harvest-feeding", Boundary::Before)
    });
    let feeding = game.timing_observation().unwrap().operation.clone();
    game.begin_attempt(0);
    let before = game.state.clone();
    let first_lease = borrow(&mut game, CardId::Slaughterman);
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(
        game == restored,
        "the reordered feeding queue changed across serialization"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "undo must restore the entire unfinished feeding state"
    );
    let lease = borrow(&mut game, CardId::Slaughterman);
    assert_ne!(lease.source.event_id, first_lease.source.event_id);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::HarvestPhaseEnd {
            event_id: feeding.event_id
        }
    );
    let mut order = Vec::new();
    for _ in 0..1_000 {
        if game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation == feeding && event.boundary == Some(Boundary::End))
        {
            break;
        }
        if let Some(observation) = game.feeding_observation() {
            order.push(observation.player);
            apply(
                &mut game,
                Command::Feed {
                    player: observation.player,
                    food: observation.required.min(observation.available_food),
                },
            );
        } else {
            progress(&mut game);
        }
    }
    assert_eq!(
        order,
        vec![2, 3, 4, 0, 1],
        "both live Slaughterman users feed after every ordinary player, in starting-player order"
    );
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| { event.operation == feeding && event.boundary == Some(Boundary::End) })
    );
}

#[test]
fn cz_jack_harvest_midphase_feed_last_copy_moves_only_unfinished_feeding() {
    for already_fed in [false, true] {
        let mut game = fixture(CardId::Slaughterman);
        until(&mut game, |game| {
            game.feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
        });
        let feeding = game
            .state
            .lifecycle
            .front()
            .unwrap()
            .event
            .operation
            .clone();
        if already_fed {
            let observation = game.feeding_observation().unwrap();
            apply(
                &mut game,
                Command::Feed {
                    player: 0,
                    food: observation.required.min(observation.available_food),
                },
            );
            until(&mut game, |game| {
                game.feeding_observation()
                    .is_some_and(|feeding| feeding.player == 2)
            });
        }
        let key = game
            .during_ability_sources()
            .into_iter()
            .find(|&(player, card, _)| player == 0 && card == CardId::JackOfAllTrades)
            .expect("Jack can borrow during the actual unfinished feeding decision")
            .2;
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(command,
                Command::ChooseEffectOption {
                    player: 0,
                    key: actual,
                    option: rule_actions::EffectOption::BorrowOccupation {
                        owner: 1,
                        card: CardId::Slaughterman,
                    },
                } if *actual == key)
            })
            .expect("the unfinished feeding decision advertises the selected occupation");
        let food = game.state.players[0].inventory[&Good::Food];
        apply(&mut game, command);
        until(&mut game, |game| {
            game.state.card_table.occupation_lease().is_some()
        });
        let lease = game.state.card_table.occupation_lease().unwrap();
        assert_eq!(
            lease.expiry,
            LeaseExpiry::HarvestPhaseEnd {
                event_id: feeding.event_id
            }
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1);
        let mut remaining = Vec::new();
        for _ in 0..1_000 {
            if game
                .state
                .lifecycle_trace
                .iter()
                .any(|event| event.operation == feeding && event.boundary == Some(Boundary::End))
            {
                break;
            }
            if let Some(observation) = game.feeding_observation() {
                remaining.push(observation.player);
                apply(
                    &mut game,
                    Command::Feed {
                        player: observation.player,
                        food: observation.required.min(observation.available_food),
                    },
                );
            } else {
                progress(&mut game);
            }
        }
        assert_eq!(
            remaining,
            if already_fed {
                vec![2, 3, 4, 1]
            } else {
                vec![2, 3, 4, 0, 1]
            }
        );
        for player in 0..PLAYER_COUNT {
            assert_eq!(
                game.state
                    .lifecycle_trace
                    .iter()
                    .filter(|event| {
                        event.operation == feeding
                            && event.boundary == Some(Boundary::During)
                            && event.actor == Some(player)
                    })
                    .count(),
                1,
                "changing the unfinished feeding order must not replay any player's During boundary"
            );
        }
        until(&mut game, |game| {
            game.state.card_table.occupation_lease().is_none()
        });
    }
}

#[test]
fn cz_jack_harvest_field_feed_last_copy_expires_before_the_planned_feeding() {
    let mut game = fixture(CardId::Slaughterman);
    until(&mut game, |game| {
        has_jack_window(game, "harvest-field", Boundary::Before)
    });
    let field = game.timing_observation().unwrap().operation.clone();
    let lease = borrow(&mut game, CardId::Slaughterman);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::HarvestPhaseEnd {
            event_id: field.event_id
        }
    );
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| { event.operation == field && event.boundary == Some(Boundary::End) })
    );
    let mut order = Vec::new();
    for _ in 0..1_000 {
        if game.state.lifecycle_trace.iter().any(|event| {
            event.operation.target == "harvest-feeding" && event.boundary == Some(Boundary::End)
        }) {
            break;
        }
        if let Some(observation) = game.feeding_observation() {
            order.push(observation.player);
            apply(
                &mut game,
                Command::Feed {
                    player: observation.player,
                    food: observation.required.min(observation.available_food),
                },
            );
        } else {
            progress(&mut game);
        }
    }
    assert_eq!(
        order,
        vec![0, 2, 3, 4, 1],
        "an expired field-phase copy cannot delay a later feeding phase"
    );
}
