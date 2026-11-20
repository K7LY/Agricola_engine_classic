//! Growth may open one ordinary occupation opportunity before its minor continuation.
use super::*;

#[test]
fn o_compulsory_education_definition_preserves_occupation_prerequisite() {
    let card = cards::card(CardId::try_from(105019).unwrap()).expect("Education must execute");
    assert_eq!(card.kind, cards::CardKind::MinorImprovement);
    assert_eq!(card.printed_points, 0);
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(
        card.prerequisite,
        cards::Prerequisite::Occupations { minimum: 1 }
    );
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("o-education-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn key(game: &Game) -> Option<BoundaryKey> {
    game.timing_observation().and_then(|timing| {
        timing
            .choices
            .into_iter()
            .find(|choice| choice.source_card == CardId::CompulsoryEducation)
            .map(|choice| choice.key)
    })
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if stop(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
                .map(|choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: timing.player,
                })
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded education continuation");
}
fn activate(game: &mut Game, card: CardId, fee: u32) {
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, Some(fee)),
            1,
        )
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &ready.quote().pay).unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
}
fn fixture(fee: u32) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
    game.state.card_table = CardTable::new([
        vec![
            CardId::Magnate,
            CardId::CompulsoryEducation,
            CardId::Conservator,
            CardId::Lover,
            CardId::SpitRoast,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    assert!(
        game.state
            .card_table
            .prepare_play_with_conditions(
                0,
                CardId::CompulsoryEducation,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                1
            )
            .is_err()
    );
    activate(&mut game, CardId::Magnate, fee);
    activate(&mut game, CardId::CompulsoryEducation, 0);
    // Isolate the growth boundary with a valid room geometry and real stock.
    let cell = game.state.players[0].farm.legal_room_cells()[0];
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap()
        .0;
    game.state.round = 14;
    game.state.current_player = Some(0);
    for player in &mut game.state.players {
        player.workers.fill(None);
    }
    game.state
        .spaces
        .push(round_space("family_growth_then_minor"));
    game
}
fn growth(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_then_minor".into(),
        },
    );
    until(game, |game| key(game).is_some());
    assert_eq!(game.state.players[0].workers.len(), 3);
}
fn card_command(game: &Game, card: CardId) -> Option<Command> {
    game.legal_actions().into_iter().find(
        |command| matches!(command, Command::ChooseCard { card: chosen, .. } if *chosen == card),
    )
}
fn choose_education(game: &mut Game) {
    let key = key(game).unwrap();
    apply(game, Command::ChooseEffect { player: 0, key });
    until(game, |game| {
        card_command(game, CardId::Conservator).is_some()
    });
}
#[test]
fn o_compulsory_education_runs_once_after_success_before_the_minor_and_pays_food_one() {
    let mut game = fixture(0);
    assert!(key(&game).is_none());
    growth(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    choose_education(&mut game);
    assert!(card_command(&game, CardId::Lover).is_none());
    assert!(card_command(&game, CardId::SpitRoast).is_none());
    let command = card_command(&game, CardId::Conservator).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("education-occupation", command.clone()).unwrap();
    restored
        .apply("education-occupation", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("education-occupation", command).unwrap(),
        accepted
    );
    assert!(game == once, "idempotent retry preserves game");
    for candidate in [&mut game, &mut restored] {
        until(candidate, |game| {
            card_command(game, CardId::SpitRoast).is_some()
        });
    }
    assert!(game == restored, "save and reload continuation agree");
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert!(key(&game).is_none());
    let command = card_command(&game, CardId::SpitRoast).unwrap();
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let cards: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::CardBody)
        .filter_map(|entry| entry.card.as_ref().map(|fact| fact.card))
        .collect();
    assert_eq!(cards, vec![CardId::Conservator, CardId::SpitRoast]);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::FamilyGrowBody)
            .count(),
        1
    );
}
#[test]
fn o_compulsory_education_decline_preserves_food_and_original_minor() {
    let mut game = fixture(0);
    growth(&mut game);
    let before = game.state.players[0].inventory.clone();
    apply(&mut game, Command::FinishTiming { player: 0 });
    until(&mut game, |game| {
        card_command(game, CardId::SpitRoast).is_some()
    });
    assert_eq!(game.state.players[0].inventory, before);
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Conservator)
    );
}

fn normal_step(game: &Game) -> Command {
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
    let legal = game.legal_actions();
    legal
        .iter()
        .find(|command| match command {
            Command::Place { space, .. } => game.state.spaces.iter().any(|candidate| {
                candidate.id == *space
                    && (!candidate.refill.is_empty() || !candidate.immediate.is_empty())
            }),
            _ => false,
        })
        .or_else(|| {
            legal
                .iter()
                .find(|command| matches!(command, Command::FinishAction { .. }))
        })
        .cloned()
        .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
}
fn normal_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..800 {
        if stop(game) {
            return;
        }
        let command = normal_step(game);
        apply(game, command);
    }
    panic!("bounded ordinary growth");
}
fn turn(game: &mut Game, round: u8) {
    normal_until(game, |game| {
        game.round() == round
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
}
fn place_normal(game: &mut Game, space: &str) {
    let worker = game.state.players[0]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
}
fn play_normal(game: &mut Game, card: CardId) {
    place_normal(game, "occupation");
    normal_until(game, |game| {
        game.legal_actions().iter().any(|command|
        matches!(command, Command::ChooseCard { card: chosen, .. } if *chosen == card))
    });
    let play = game
        .card_choices_for_card_at(0, "occupation", card)
        .into_iter()
        .next()
        .unwrap();
    apply(game, play);
}
#[test]
fn o_compulsory_education_normal_k_o_lover_save_retry_undo_public_record() {
    let mut game = Game::with_decks(502, 0, vec![Deck::K, Deck::O]).unwrap();
    for card in [CardId::CompulsoryEducation, CardId::Lover, CardId::Acrobat] {
        assert!(game.state.card_table.hand(0).unwrap().contains(&card));
    }
    play_normal(&mut game, CardId::Acrobat);
    turn(&mut game, 1);
    place_normal(&mut game, "starting_player");
    normal_until(&mut game, |game| {
        card_command(game, CardId::CompulsoryEducation).is_some()
    });
    let command = card_command(&game, CardId::CompulsoryEducation).unwrap();
    apply(&mut game, command);
    turn(&mut game, 2);
    place_normal(&mut game, "day_laborer");
    turn(&mut game, 2);
    place_normal(&mut game, "fishing");
    turn(&mut game, 3);
    place_normal(&mut game, "day_laborer");
    turn(&mut game, 3);
    let checkpoint = game.clone();
    play_normal(&mut game, CardId::Lover);
    normal_until(&mut game, |game| key(game).is_some());
    assert_eq!(game.state.players[0].workers.len(), 3);
    let command = Command::ChooseEffect {
        player: 0,
        key: key(&game).unwrap(),
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = game.apply("normal-education", command.clone()).unwrap();
    restored.apply("normal-education", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("normal-education", command).unwrap(), accepted);
    assert!(game == once, "idempotent retry preserves game");
    for candidate in [&mut game, &mut restored] {
        normal_until(candidate, |game| {
            game.legal_actions().iter().any(|command| {
                matches!(command, Command::ChooseCard {card, ..}
                if cards::metadata(*card).kind == cards::CardKind::Occupation)
            })
        });
    }
    assert!(game == restored, "save and reload continuation agree");
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseCard {card, ..}
            if cards::metadata(*card).kind == cards::CardKind::Occupation)
        })
        .unwrap();
    let selected = match &command {
        Command::ChooseCard { card, .. } => *card,
        _ => unreachable!(),
    };
    let before_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    for candidate in [&mut game, &mut restored] {
        apply(candidate, command.clone());
        normal_until(candidate, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
    }
    assert!(game == restored, "save and reload continuation agree");
    let fact = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::CardBody)
        .filter_map(|entry| entry.card.as_ref())
        .find(|fact| fact.card == selected)
        .unwrap();
    assert_eq!(fact.payment.get(&Good::Food), Some(&1));
    assert!(before_food >= 1);
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "public record reproduces state"
    );
    assert!(replay.record() == record, "replay preserves record");
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == checkpoint.state,
        "Undo restores checkpoint"
    );
    assert!(
        restored.record() == checkpoint.record(),
        "Undo restores record"
    );
}

#[test]
fn o_compulsory_education_unaffordable_occupation_does_not_block_the_minor() {
    let mut game = fixture(2);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_then_minor".into(),
        },
    );
    until(&mut game, |game| {
        card_command(game, CardId::SpitRoast).is_some()
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert!(key(&game).is_none());
}
