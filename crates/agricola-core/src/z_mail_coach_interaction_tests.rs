use super::*;
use crate::farm::{CellId, Crop, FarmPlan, Planting};

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("mail-interaction-{}", game.ledger.len()),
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
    let actions = game.legal_actions();
    for space in [
        "day_laborer",
        "fishing",
        "p5_build_room_or_traveling_players",
        "grain_seeds",
        "p5_clay_3",
        "clay_pit",
        "reed_bank",
        "starting_player",
        "plow_field",
        "p5_wood_4",
        "p5_reed_stone_wood",
        "forest",
    ] {
        if let Some(command) = actions.iter().find(
            |command| matches!(command, Command::Place { space: actual, .. } if actual == space),
        ) {
            return command.clone();
        }
    }
    game.recommend().unwrap_or(Command::Advance)
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_000 {
        if stop(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!("Mail interaction did not reach its expected boundary");
}

fn finish_action(game: &mut Game) {
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let conditions = game.card_play_conditions(player, Some(0));
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            conditions,
            game.state.round,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(
            prepared,
            activation,
            conditions.farm,
            cards::CardPlayTiming::Ordinary,
        )
        .unwrap();
}

fn fixture(owner_cards: &[CardId], actor_cards: &[CardId]) -> Game {
    let mut game = Game::new(120_329, 1).unwrap();
    finish_action(&mut game);
    game.state.card_table = CardTable::new(std::array::from_fn(|player| match player {
        0 => std::iter::once(CardId::MailCoachDriver)
            .chain(owner_cards.iter().copied())
            .collect(),
        1 => actor_cards.to_vec(),
        _ => vec![],
    }))
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 20)]);
    }
    activate(&mut game, 0, CardId::MailCoachDriver);
    for &card in owner_cards {
        activate(&mut game, 0, card);
    }
    game
}

fn choice(game: &Game, card: CardId) -> Option<Command> {
    let timing = game.timing_observation()?;
    let selected = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == card)?;
    Some(Command::ChooseEffect {
        player: timing.player,
        key: selected.key,
    })
}

fn after_recorded(game: &Game, operation: u64) -> bool {
    game.state.lifecycle_trace.iter().any(|event| {
        event.operation.event_id == operation && event.boundary == Some(Boundary::After)
    })
}

#[test]
fn z_mail_interaction_wood_buyer_can_buy_on_actual_home_receipt_after_immediate_woodcutter() {
    let mut game = fixture(&[CardId::WoodBuyer], &[CardId::Woodcutter]);
    activate(&mut game, 1, CardId::Woodcutter);
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "forest")
        .unwrap()
        .accumulation = goods(&[(Good::Wood, 3)]);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "forest".into(),
        },
    );
    for _ in 0..150 {
        assert!(choice(&game, CardId::WoodBuyer).is_none());
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command = next_command(&game);
        apply(&mut game, command);
    }
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    let held = game.deferred_action_receipts()[0].clone();
    assert_eq!(held.bundles[0].goods, goods(&[(Good::Wood, 3)]));
    let receipt_id = held.bundles[0].receive_event_id;
    drive(&mut game, |game| {
        choice(game, CardId::WoodBuyer).is_some() || after_recorded(game, receipt_id)
    });
    assert_eq!(game.state.phase, Phase::ReturnHome);
    let purchase = choice(&game, CardId::WoodBuyer)
        .expect("the actual returning-home wood receipt must offer Wood Buyer");
    assert_eq!(
        game.timing_observation().unwrap().operation.event_id,
        receipt_id
    );
    apply(&mut game, purchase);
    drive(&mut game, |game| after_recorded(game, receipt_id));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&3));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&21));
}

#[test]
fn z_mail_interaction_home_vegetable_uses_later_played_sower_before_queued_full_harvest() {
    let mut game = fixture(&[], &[CardId::MarketWoman, CardId::Gardener, CardId::Sower]);
    activate(&mut game, 1, CardId::MarketWoman);
    activate(&mut game, 1, CardId::Gardener);
    game.state.round = 9;
    game.state.spaces.push(round_space("vegetable"));
    let field = CellId::try_from(2).unwrap();
    game.state.players[1].farm = game.state.players[1]
        .farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![field],
        })
        .unwrap()
        .0;
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "vegetable".into(),
        },
    );
    finish_action(&mut game);
    assert!(
        !game.state.players[1]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert!(!game.state.players[1].inventory.contains_key(&Good::Grain));
    let held = game.deferred_action_receipts()[0].clone();
    assert_eq!(held.bundles[0].goods, goods(&[(Good::Vegetable, 1)]));
    drive(&mut game, |game| {
        game.state.current_player == Some(1)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 1,
            space: "occupation".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Sower,
            cost: CostChoice::Resources,
        },
    );
    finish_action(&mut game);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Sower)
    );
    drive(&mut game, |game| {
        choice(game, CardId::Sower).is_some()
            || game.state.lifecycle_trace.iter().any(|event| {
                event.operation.target == "return-home-phase"
                    && event.boundary == Some(Boundary::End)
            })
    });
    let sow = choice(&game, CardId::Sower)
        .expect("actual home receipt must activate Sower played after the work-phase take");
    assert_eq!(game.state.phase, Phase::ReturnHome);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.event_id, held.bundles[0].receive_event_id);
    assert_eq!(game.full_harvest_ancestor(&timing.operation), None);
    let harvest_id = game
        .state
        .round_context
        .harvest_id
        .expect("round 9 schedules its full harvest");
    assert!(
        game.state
            .lifecycle
            .iter()
            .any(|step| step.event.operation.target == "harvest"
                && step.event.boundary == Some(Boundary::Start))
    );
    apply(&mut game, sow);
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            player: 1,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: field.into(),
                    crop: Crop::Vegetable,
                }],
            },
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
            decline_hedge_keeper: false,
        },
    );
    drive(&mut game, |game| {
        game.state.lifecycle_trace.iter().any(|event| {
            event.operation.target == "return-home-phase" && event.boundary == Some(Boundary::End)
        })
    });
    assert_eq!(game.state.players[1].farm.field_stacks(field)[0].count, 2);
    assert!(
        !game.state.players[1]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert_eq!(game.state.players[1].inventory.get(&Good::Grain), Some(&2));
    assert!(game.deferred_action_receipts().is_empty());
    drive(&mut game, |game| {
        game.state.lifecycle_trace.iter().any(|event| {
            event.operation.event_id == harvest_id && event.boundary == Some(Boundary::Start)
        })
    });
    assert_eq!(game.state.phase, Phase::Harvest);
}

#[test]
fn z_mail_interaction_first_reed_and_stone_buyers_intervene_at_take_before_home() {
    for (buyer, good, space) in [
        (CardId::ReedBuyer, Good::Reed, "reed_bank"),
        (CardId::StoneBuyer, Good::Stone, "stone_1"),
    ] {
        let mut game = fixture(&[buyer], &[]);
        game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
        game.state.round = 5;
        if space == "stone_1" {
            game.state.spaces.push(round_space(space));
        }
        game.state
            .spaces
            .iter_mut()
            .find(|candidate| candidate.id == space)
            .unwrap()
            .accumulation = goods(&[(good, 2)]);
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: space.into(),
            },
        );
        drive(&mut game, |game| {
            choice(game, buyer).is_some()
                || (game.state.pending.is_none() && game.state.lifecycle.is_empty())
        });
        assert_eq!(game.state.phase, Phase::Work);
        let purchase = choice(&game, buyer).expect(
            "a first-take buyer must intervene in Work even when the remaining goods are held",
        );
        apply(&mut game, purchase);
        finish_action(&mut game);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        assert_eq!(game.state.players[0].inventory.get(&good), Some(&1));
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&22));
        assert!(!game.state.players[1].inventory.contains_key(&good));
        let held = game.deferred_action_receipts()[0].clone();
        assert_eq!(held.bundles[0].goods, goods(&[(good, 1)]));
        let receipt_id = held.bundles[0].receive_event_id;
        for _ in 0..1_000 {
            if after_recorded(&game, receipt_id) {
                break;
            }
            assert!(
                choice(&game, buyer).is_none(),
                "home receipt is not a second first-take opportunity"
            );
            let command = next_command(&game);
            apply(&mut game, command);
        }
        assert!(after_recorded(&game, receipt_id));
        assert_eq!(game.state.players[1].inventory.get(&good), Some(&1));
        assert_eq!(game.state.players[0].inventory.get(&good), Some(&1));
    }
}
