//! Bonus points follow completed growth, including workerless harvest growth.
use super::*;
use crate::farm::FarmPlan;
use crate::wood_carver::FarmDiscount;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("prodigy-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn next_command(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map(|choice| Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    if let Some(feeding) = game.feeding_observation() {
        return Command::Feed {
            player: feeding.player,
            food: feeding.required.min(feeding.available_food),
        };
    }
    game.recommend().unwrap_or(Command::Advance)
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if stop(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!("Child Prodigy interaction did not reach its expected boundary");
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            Some(0),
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

fn add_room(game: &mut Game, player: usize) {
    let cell = game.state.players[player].farm.legal_room_cells()[0];
    let (farm, cost) = game.state.players[player]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[player].inventory, &cost).unwrap();
    game.state.players[player].farm = farm;
}

fn fixture(owner_cards: &[CardId], other_cards: &[CardId]) -> Game {
    let mut game = Game::new(105_012, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| match player {
        0 => std::iter::once(CardId::ChildProdigy)
            .chain(owner_cards.iter().copied())
            .collect(),
        1 => other_cards.to_vec(),
        _ => vec![],
    }))
    .unwrap();
    for player in 0..PLAYER_COUNT {
        game.state.players[player].inventory =
            goods(&[(Good::Food, 20), (Good::Wood, 5), (Good::Reed, 2)]);
        add_room(&mut game, player);
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    drive(&mut game, settled);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
    for card in std::iter::once(CardId::ChildProdigy).chain(owner_cards.iter().copied()) {
        activate(&mut game, 0, card);
    }
    for &card in other_cards {
        activate(&mut game, 1, card);
    }
    game
}

fn effect_key(game: &Game, card: CardId) -> Option<BoundaryKey> {
    game.timing_observation().and_then(|timing| {
        timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .map(|choice| choice.key)
    })
}

fn beauty_command(game: &Game, player: usize) -> Option<Command> {
    game.during_ability_sources()
        .into_iter()
        .find(|(owner, card, _)| *owner == player && *card == CardId::VillageBeauty)
        .map(|(_, _, key)| Command::ChooseEffect { player, key })
}

fn pay_wood(game: &mut Game, amount: u32) {
    let key = effect_key(game, CardId::ChildProdigy).expect("successful own growth offers payment");
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Wood, amount)]),
            goods: Inventory::new(),
        },
    };
    assert!(game.legal_actions().contains(&command));
    apply(game, command);
}

fn points(game: &Game, player: usize) -> i64 {
    earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, player)
}

#[test]
fn o_child_prodigy_interaction_after_feeding_beauty_twins_scores_once_and_keeps_newborns() {
    let mut game = fixture(
        &[CardId::VillageBeauty, CardId::MotherOfTwins],
        &[CardId::Midwife],
    );
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    drive(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    let feeding = game.feeding_observation().unwrap();
    assert_eq!(feeding.required, 4);
    apply(
        &mut game,
        Command::Feed {
            player: 0,
            food: feeding.required,
        },
    );
    drive(&mut game, |game| {
        game.state.lifecycle_trace.iter().any(|event| {
            event.actor == Some(0) && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
        }) && beauty_command(game, 0).is_some()
    });
    let command = beauty_command(&game, 0).unwrap();
    apply(&mut game, command);
    drive(&mut game, |game| {
        effect_key(game, CardId::MotherOfTwins).is_some()
    });
    let key = effect_key(&game, CardId::MotherOfTwins).unwrap();
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    drive(&mut game, |game| {
        effect_key(game, CardId::ChildProdigy).is_some()
    });
    assert_eq!(game.state.players[0].workers.len(), 4);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    pay_wood(&mut game, 2);
    pay_wood(&mut restored, 2);
    for candidate in [&mut game, &mut restored] {
        drive(candidate, |game| {
            game.state.round == 5 && game.state.phase == Phase::Work && settled(game)
        });
    }
    assert!(
        game == restored,
        "harvest continuation survives the suspended growth save"
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&10));
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2, 3]));
    assert_eq!(points(&game, 0), 2);
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&18));
    let growths: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::FamilyGrowBody)
        .filter_map(|event| event.family.as_ref())
        .collect();
    assert_eq!(growths.len(), 1);
    assert_eq!(growths[0].newborn_workers, vec![2, 3]);
    assert_eq!(
        growths[0].origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::VillageBeauty
        }
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter(|event| matches!(
                &event.result,
                Some(LifecycleResult::AbilityConversion { source, .. })
                    if source.card() == CardId::ChildProdigy
            ))
            .count(),
        1
    );
}

#[test]
fn o_child_prodigy_interaction_other_players_growth_preserves_first_own_payment() {
    let mut game = fixture(&[CardId::VillageBeauty], &[]);
    game.state.round = 14;
    game.state.current_player = Some(1);
    game.state
        .spaces
        .push(round_space("family_growth_without_room"));
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "family_growth_without_room".into(),
        },
    );
    for _ in 0..250 {
        assert!(effect_key(&game, CardId::ChildProdigy).is_none());
        if settled(&game) {
            break;
        }
        let command = next_command(&game);
        apply(&mut game, command);
    }
    assert!(settled(&game));
    assert_eq!(game.state.players[1].workers.len(), 3);
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
    assert_eq!(points(&game, 0), 0);

    let command = beauty_command(&game, 0).expect("owner can take a separate growth");
    apply(&mut game, command);
    drive(&mut game, |game| {
        effect_key(game, CardId::ChildProdigy).is_some()
    });
    pay_wood(&mut game, 2);
    drive(&mut game, settled);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(points(&game, 0), 2);
    assert_eq!(points(&game, 1), 0);
}

#[test]
fn o_child_prodigy_interaction_wood_payment_preserves_carver_and_is_not_a_pieceworker_receipt() {
    let mut game = fixture(&[CardId::WoodCarver, CardId::Pieceworker], &[]);
    let carver = game.wood_carver_available(0).unwrap();
    game.state.round = 14;
    game.state.current_player = Some(0);
    game.state.players[0].workers.fill(None);
    game.state
        .spaces
        .push(round_space("family_growth_without_room"));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_without_room".into(),
        },
    );
    drive(&mut game, |game| {
        effect_key(game, CardId::ChildProdigy).is_some()
    });
    pay_wood(&mut game, 2);
    for _ in 0..250 {
        assert!(effect_key(&game, CardId::Pieceworker).is_none());
        if settled(&game) {
            break;
        }
        let command = next_command(&game);
        apply(&mut game, command);
    }
    assert!(settled(&game));
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(points(&game, 0), 2);
    assert_eq!(game.wood_carver_available(0), Some(carver));
    assert_eq!(game.source_uses(carver.use_key()), 0);

    game.state.current_player = Some(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "build_rooms_or_stables".into(),
        },
    );
    drive(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let stable = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Build { rooms, stables },
                    wood_carver: Some(FarmDiscount::Stables {}),
                    ..
                } if rooms.is_empty() && stables.len() == 1
            )
        })
        .expect("remaining wood buys an ordinary discounted stable");
    apply(&mut game, stable);
    drive(&mut game, settled);
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert_eq!(game.source_uses(carver.use_key()), 1);
}
