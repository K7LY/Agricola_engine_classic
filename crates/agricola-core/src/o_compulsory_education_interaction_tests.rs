//! Completed growth keeps occupation grants ordered with other growth effects.
use super::*;
use crate::farm::FarmPlan;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("education-interaction-{}", game.ledger.len()),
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
    panic!("education interaction did not reach its expected boundary");
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn activate(game: &mut Game, card: CardId) {
    let conditions = game.card_play_conditions(0, Some(0));
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            conditions,
            1,
        )
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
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

fn fixture(owned: &[CardId], hand: &[CardId]) -> Game {
    let mut game = Game::new(105_019, 0).unwrap();
    drive(&mut game, settled);
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        if player == 0 {
            [CardId::Magnate, CardId::CompulsoryEducation]
                .into_iter()
                .chain(owned.iter().copied())
                .chain(hand.iter().copied())
                .collect()
        } else {
            vec![]
        }
    }))
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 20), (Good::Wood, 10), (Good::Reed, 4)]);
    }
    for card in [CardId::Magnate, CardId::CompulsoryEducation]
        .into_iter()
        .chain(owned.iter().copied())
    {
        activate(&mut game, card);
    }
    game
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

fn key(game: &Game, card: CardId) -> Option<BoundaryKey> {
    game.timing_observation().and_then(|timing| {
        timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .map(|choice| choice.key)
    })
}

fn choose_effect(game: &mut Game, card: CardId) {
    let effect_key = key(game, card).expect("expected growth effect");
    apply(
        game,
        Command::ChooseEffect {
            player: 0,
            key: effect_key,
        },
    );
}

fn card_choice(game: &Game, card: CardId) -> Option<Command> {
    game.legal_actions().into_iter().find(
        |command| matches!(command, Command::ChooseCard { card: selected, .. } if *selected == card),
    )
}

fn play_granted_occupation(game: &mut Game, card: CardId) {
    choose_effect(game, CardId::CompulsoryEducation);
    drive(game, |game| card_choice(game, card).is_some());
    let occupation = card_choice(game, card).unwrap();
    apply(game, occupation);
}

fn pay_prodigy(game: &mut Game) {
    let effect_key = key(game, CardId::ChildProdigy).unwrap();
    apply(
        game,
        Command::ChooseEffectOption {
            player: 0,
            key: effect_key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Wood, 2)]),
                goods: Inventory::new(),
            },
        },
    );
}

fn place_growth(game: &mut Game, player: usize, space: &str) {
    game.state.round = 14;
    game.state.current_player = Some(player);
    if !game
        .state
        .spaces
        .iter()
        .any(|candidate| candidate.id == space)
    {
        game.state.spaces.push(round_space(space));
    }
    apply(
        game,
        Command::Place {
            player,
            worker: 0,
            space: space.into(),
        },
    );
}

#[test]
fn o_education_interaction_twins_keep_one_occupation_and_both_prodigy_orders_before_minor() {
    for education_first in [false, true] {
        let mut game = fixture(
            &[CardId::MotherOfTwins, CardId::ChildProdigy],
            &[CardId::Conservator, CardId::SpitRoast],
        );
        add_room(&mut game, 0);
        place_growth(&mut game, 0, "family_growth_then_minor");
        drive(&mut game, |game| key(game, CardId::MotherOfTwins).is_some());
        choose_effect(&mut game, CardId::MotherOfTwins);
        drive(&mut game, |game| {
            key(game, CardId::CompulsoryEducation).is_some()
                && key(game, CardId::ChildProdigy).is_some()
        });
        assert_eq!(game.state.players[0].workers.len(), 4);
        if education_first {
            play_granted_occupation(&mut game, CardId::Conservator);
            drive(&mut game, |game| key(game, CardId::ChildProdigy).is_some());
            pay_prodigy(&mut game);
        } else {
            pay_prodigy(&mut game);
            drive(&mut game, |game| {
                key(game, CardId::CompulsoryEducation).is_some()
            });
            play_granted_occupation(&mut game, CardId::Conservator);
        }
        drive(&mut game, |game| {
            card_choice(game, CardId::SpitRoast).is_some()
        });
        assert!(key(&game, CardId::CompulsoryEducation).is_none());
        assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
        let minor = card_choice(&game, CardId::SpitRoast).unwrap();
        apply(&mut game, minor);
        drive(&mut game, settled);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&16));
        assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
        assert_eq!(
            earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
            2
        );
        let growths: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::FamilyGrowBody)
            .filter_map(|event| event.family.as_ref())
            .collect();
        assert_eq!(growths.len(), 1);
        assert_eq!(growths[0].newborn_workers, vec![2, 3]);
        let plays: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::CardBody)
            .filter_map(|event| event.card.as_ref())
            .collect();
        assert_eq!(plays.len(), 2);
        assert_eq!(plays[0].card, CardId::Conservator);
        assert_eq!(plays[0].payment, goods(&[(Good::Food, 1)]));
        assert_eq!(plays[1].card, CardId::SpitRoast);
    }
}

#[test]
fn o_education_interaction_after_feeding_beauty_uses_dance_prefunding_and_restores_harvest() {
    let mut game = fixture(&[CardId::VillageBeauty], &[CardId::DanceInstructor]);
    add_room(&mut game, 0);
    game.state.players[0].inventory.insert(Good::Food, 7);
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
        }) && game
            .during_ability_sources()
            .iter()
            .any(|(player, card, _)| *player == 0 && *card == CardId::VillageBeauty)
    });
    let beauty_key = game
        .during_ability_sources()
        .into_iter()
        .find(|(player, card, _)| *player == 0 && *card == CardId::VillageBeauty)
        .unwrap()
        .2;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: beauty_key,
        },
    );
    drive(&mut game, |game| {
        key(game, CardId::CompulsoryEducation).is_some()
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[0].workers.len(), 3);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for candidate in [&mut game, &mut restored] {
        play_granted_occupation(candidate, CardId::DanceInstructor);
        drive(candidate, |game| {
            game.state.round == 5 && game.state.phase == Phase::Work && settled(game)
        });
    }
    assert!(
        game == restored,
        "saved growth must resume the same harvest"
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::DanceInstructor)
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    let play = game
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::CardBody
                && event
                    .card
                    .as_ref()
                    .is_some_and(|fact| fact.card == CardId::DanceInstructor)
        })
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(play.payment, goods(&[(Good::Food, 1)]));
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::FamilyGrowBody
            && event.family.as_ref().is_some_and(|fact| {
                fact.origin
                    == FamilyGrowthOrigin::CardEffect {
                        source: CardId::VillageBeauty,
                    }
            })
    }));
}

#[test]
fn o_education_interaction_wet_nurse_room_build_returns_after_one_paid_occupation() {
    let mut game = fixture(&[CardId::WetNurse], &[CardId::Conservator]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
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
    let build = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. }
            if rooms.len() == 1 && stables.is_empty())
        })
        .unwrap();
    apply(&mut game, build);
    drive(&mut game, |game| key(game, CardId::WetNurse).is_some());
    let growth = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::GrowFamily { count: 1 },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, growth);
    drive(&mut game, |game| {
        key(game, CardId::CompulsoryEducation).is_some()
    });
    play_granted_occupation(&mut game, CardId::Conservator);
    drive(&mut game, settled);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&18));
    let growths: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::FamilyGrowBody)
        .filter_map(|event| event.family.as_ref())
        .collect();
    assert_eq!(growths.len(), 1);
    assert_eq!(
        growths[0].origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::WetNurse
        }
    );
    assert_eq!(game.state.current_player, Some(1));
}

#[test]
fn o_education_interaction_foreign_growth_keeps_the_next_own_offer_available() {
    let mut game = fixture(&[], &[CardId::Conservator]);
    add_room(&mut game, 1);
    place_growth(&mut game, 1, "family_growth_then_minor");
    for _ in 0..250 {
        assert!(key(&game, CardId::CompulsoryEducation).is_none());
        if settled(&game) {
            break;
        }
        let command = next_command(&game);
        apply(&mut game, command);
    }
    assert!(settled(&game));
    assert_eq!(game.state.players[1].workers.len(), 3);
    assert_eq!(game.state.players[0].workers.len(), 2);
    place_growth(&mut game, 0, "family_growth_without_room");
    drive(&mut game, |game| {
        key(game, CardId::CompulsoryEducation).is_some()
    });
    play_granted_occupation(&mut game, CardId::Conservator);
    drive(&mut game, settled);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&19));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Conservator)
    );
}
