use super::*;
use crate::farm::{Animal, AnimalPen, AnimalPlacement, CellId, FarmPlan};
use crate::z_animal_fences::FarmCardMovement;

fn cell(index: u8) -> CellId {
    CellId::try_from(index).unwrap()
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("housing-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn next(game: &Game) -> Command {
    if let Some(housing) = game.housing_observation() {
        return Command::ChooseHousing {
            player: housing.player,
            plan: housing.recommended,
        };
    }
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
    let legal = game.legal_actions();
    if let Some(command) = legal
        .iter()
        .find(|command| matches!(command, Command::FinishAction { .. }))
    {
        return command.clone();
    }
    for preferred in [
        "day_laborer",
        "fishing",
        "grain_seeds",
        "reed_bank",
        "p5_wood_4",
        "forest",
        "p5_clay_3",
        "clay_pit",
        "p5_reed_stone_wood",
        "vegetable_seeds",
    ] {
        if let Some(command) = legal
            .iter()
            .find(|command| matches!(command, Command::Place { space, .. } if space == preferred))
        {
            return command.clone();
        }
    }
    game.recommend().unwrap_or(Command::Advance)
}

#[track_caller]
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_500 {
        if stop(game) {
            return;
        }
        let command = next(game);
        apply(game, command);
    }
    panic!("housing interaction did not reach its boundary");
}

fn turn(game: &mut Game, round: u8) {
    drive(game, |game| {
        settled(game) && game.round() == round && game.state.current_player == Some(0)
    });
}

fn place(game: &mut Game, player: usize, space: &str) {
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::Place { player: actor, space: target, .. }
            if *actor == player && target == space)
        })
        .expect("player can use the intended action space");
    apply(game, command);
}

fn fixture(hand: &[CardId], fenced: bool) -> Game {
    let mut game = Game::new(105_020, 0).unwrap();
    turn(&mut game, 1);
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        if player == 0 { hand.to_vec() } else { vec![] }
    }))
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 80), (Good::Wood, 20), (Good::Reed, 20)]);
    }
    let mut farm = farm::Farm::new()
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(14)],
        })
        .unwrap()
        .0;
    if fenced {
        farm = farm
            .plan(FarmPlan::Fence {
                edges: cell(14).edges().into(),
            })
            .unwrap()
            .0;
    }
    game.state.players[0].farm = farm;
    game
}

fn choice(game: &Game, card: CardId) -> Option<Command> {
    game.legal_actions().into_iter().find(|command| {
        matches!(command, Command::ChooseCard { card: selected, .. } if *selected == card)
    })
}

fn start_card(game: &mut Game, space: &str, card: CardId) {
    place(game, 0, space);
    drive(game, |game| choice(game, card).is_some());
    let command = choice(game, card).unwrap();
    apply(game, command);
}

fn play(game: &mut Game, space: &str, card: CardId) {
    start_card(game, space, card);
    drive(game, settled);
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

fn convert(game: &mut Game) {
    start_card(game, "starting_player", CardId::EmergencyHousing);
    drive(game, |game| key(game, CardId::EmergencyHousing).is_some());
    let key = key(game, CardId::EmergencyHousing).unwrap();
    apply(
        game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::FarmCardMovement {
                movement: FarmCardMovement::ConvertStableToFamilyRoom { cell: cell(14) },
            },
        },
    );
    drive(game, settled);
}

fn growth_round(game: &Game) -> u8 {
    game.round_order
        .iter()
        .position(|space| space == "family_growth_then_minor")
        .unwrap() as u8
        + 1
}

#[test]
fn o_housing_interaction_twins_use_the_converted_room_for_one_growth_operation() {
    let mut game = fixture(&[CardId::EmergencyHousing, CardId::MotherOfTwins], false);
    play(&mut game, "occupation", CardId::MotherOfTwins);
    turn(&mut game, 1);
    convert(&mut game);
    let round = growth_round(&game);
    turn(&mut game, round);
    let food = game.state.players[0].inventory[&Good::Food];
    place(&mut game, 0, "family_growth_then_minor");
    drive(&mut game, |game| key(game, CardId::MotherOfTwins).is_some());
    let key = key(&game, CardId::MotherOfTwins).unwrap();
    let command = Command::ChooseEffect { player: 0, key };
    let receipt = game.apply("housing-twins", command.clone()).unwrap();
    assert!(
        game.apply("housing-twins", command).unwrap() == receipt,
        "twins retry changed its receipt"
    );
    let mut resumed: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for candidate in [&mut game, &mut resumed] {
        drive(candidate, settled);
    }
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2, 3]));
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 3);
    assert_eq!(game.state.players[0].farm.room_count(), 2);
    assert_eq!(game.state.players[0].farm.family_room_count(), 3);
    assert_eq!(game.family_growth_capacity(0, true), 0);
    assert_eq!(resumed.state.players[0].workers.len(), 4);
    let growths: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::FamilyGrowBody)
        .filter_map(|event| event.family.as_ref())
        .collect();
    assert_eq!(growths.len(), 1);
    assert_eq!(growths[0].newborn_workers, vec![2, 3]);
}

#[test]
fn o_housing_interaction_reed_hut_resident_can_join_the_family_in_the_converted_room() {
    let mut game = fixture(
        &[
            CardId::EmergencyHousing,
            CardId::ReedHut,
            CardId::AdoptiveParents,
        ],
        false,
    );
    play(&mut game, "occupation", CardId::AdoptiveParents);
    turn(&mut game, 1);
    play(&mut game, "starting_player", CardId::ReedHut);
    turn(&mut game, 2);
    convert(&mut game);
    let round = growth_round(&game);
    turn(&mut game, round);
    let resident_activation = game.state.players[0]
        .reed_hut_resident
        .as_ref()
        .unwrap()
        .activation_event_id;
    place(&mut game, 0, "family_growth_then_minor");
    let admit = Command::ChooseFamilyGrowthDestination {
        player: 0,
        destination: FamilyGrowthDestination::ReedHutResident,
    };
    drive(&mut game, |game| game.legal_actions().contains(&admit));
    apply(&mut game, admit);
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseEffectOption {
            option: EffectOption::AdoptNewborns { workers }, ..
        } if workers == &[2])
        })
    });
    let adopt = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseEffectOption {
            option: EffectOption::AdoptNewborns { workers }, ..
        } if workers == &[2])
        })
        .unwrap();
    let mut resumed: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for candidate in [&mut game, &mut resumed] {
        apply(candidate, adopt.clone());
        drive(candidate, settled);
        assert_eq!(candidate.state.players[0].workers.len(), 3);
        assert!(candidate.state.players[0].reed_hut_resident.is_none());
        assert!(!candidate.state.players[0].newborns.contains(&2));
        assert!(candidate.worker_availability(0, 2).unwrap().is_available());
    }
    let growth = game
        .state
        .trace
        .iter()
        .filter_map(|event| event.family.as_ref())
        .next_back()
        .unwrap();
    assert_eq!(
        growth
            .reed_hut_admission
            .as_ref()
            .unwrap()
            .activation_event_id,
        resident_activation
    );
    assert_eq!(game.family_growth_capacity(0, true), 0);
}

#[test]
fn o_housing_interaction_madonna_return_keeps_the_established_room_and_stable() {
    let mut game = fixture(
        &[
            CardId::EmergencyHousing,
            CardId::SpitRoast,
            CardId::MadonnaStatue,
        ],
        false,
    );
    convert(&mut game);
    turn(&mut game, 2);
    play(&mut game, "starting_player", CardId::SpitRoast);
    turn(&mut game, 3);
    let before = game.state.players[0].farm.clone();
    start_card(&mut game, "starting_player", CardId::MadonnaStatue);
    drive(&mut game, settled);
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::EmergencyHousing)
    );
    assert!(
        game.state.players[0].farm == before,
        "return undid a completed farm conversion"
    );
    assert_eq!(game.family_growth_capacity(0, true), 1);
    assert!(
        game.state.players[0]
            .farm
            .convert_stable_to_family_room(cell(14))
            .is_err()
    );
    let round = growth_round(&game);
    turn(&mut game, round);
    place(&mut game, 0, "family_growth_then_minor");
    drive(&mut game, settled);
    assert_eq!(game.state.players[0].workers.len(), 3);
}

#[test]
fn o_housing_interaction_dozing_bull_rearranges_fences_around_the_same_converted_stable() {
    let mut game = fixture(&[CardId::EmergencyHousing, CardId::DozingBull], true);
    game.state.players[0].inventory.insert(Good::Cattle, 1);
    game.state.players[0].housing = vec![AnimalPlacement {
        pen: AnimalPen::House {},
        animal: Animal::Cattle,
        count: 1,
    }];
    play(&mut game, "starting_player", CardId::DozingBull);
    turn(&mut game, 2);
    convert(&mut game);
    for (target, points) in [(cell(13), 0), (cell(14), 1)] {
        let mut edges = target.edges().to_vec();
        edges.sort();
        let (player, _, key) = game
            .during_ability_sources()
            .into_iter()
            .find(|(_, card, _)| *card == CardId::DozingBull)
            .unwrap();
        let command = Command::ChooseEffectOption {
            player,
            key,
            option: EffectOption::FarmCardMovement {
                movement: FarmCardMovement::RearrangeFences {
                    edges,
                    placements: vec![AnimalPlacement {
                        pen: AnimalPen::House {},
                        animal: Animal::Cattle,
                        count: 1,
                    }],
                },
            },
        };
        assert!(
            game.legal_actions().contains(&command),
            "the selected one-cell pasture must be a listed fence rearrangement"
        );
        apply(&mut game, command);
        drive(&mut game, settled);
        let farm = &game.state.players[0].farm;
        assert_eq!(farm.stable_family_room(), Some(cell(14)));
        assert_eq!(farm.stables().len(), 1);
        assert_eq!(farm.family_room_count(), 3);
        assert_eq!(farm.pastures()[0].capacity, 2);
        assert_eq!(farm.score(&Inventory::new()).fenced_stables, points);
        assert_eq!(game.state.players[0].inventory[&Good::Cattle], 1);
        assert!(!farm.animal_capacities().iter().any(|capacity| {
            matches!(capacity.pen, AnimalPen::UnfencedStable { cell: stable } if stable == cell(14))
        }));
    }
}
