//! Food stock, card income, and the family requirement remain distinct inputs.
use super::*;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("o-vagabond-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn continuation(game: &Game) -> Command {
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
    if let Some(housing) = game.housing_observation() {
        return Command::ChooseHousing {
            player: housing.player,
            plan: housing.recommended,
        };
    }
    game.recommend().unwrap_or(Command::Advance)
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if stop(game) {
            return;
        }
        let command = continuation(game);
        apply(game, command);
    }
    panic!("bounded Vagabond interaction continuation");
}

fn fixture(owned: &[CardId], unplayed: &[CardId], inventory: Inventory) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = owned
        .iter()
        .chain(unplayed)
        .copied()
        .filter(|&card| cards::metadata(card).kind != cards::CardKind::MajorImprovement)
        .collect();
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    game.state.players[0].inventory = inventory;
    for &card in owned {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game
}

fn end_work(game: &mut Game, round: u8) {
    game.state.round = round;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for actor in &mut game.state.players {
        actor.workers.fill(Some("forest".into()));
        if let Some(resident) = &mut actor.reed_hut_resident {
            resident.space = Some("fishing".into());
        }
    }
}

fn owner_feeds(game: &Game) -> bool {
    game.feeding_observation()
        .is_some_and(|feeding| feeding.player == 0)
}

fn pay_and_resume(game: &mut Game, food: u32, expected_required: u32, expected_begging: u32) {
    let checkpoint = game.clone();
    assert_eq!(
        game.feeding_observation().unwrap().required,
        expected_required
    );
    let command = Command::Feed { player: 0, food };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("interaction-feed", command.clone()).unwrap();
    restored.apply("interaction-feed", command.clone()).unwrap();
    assert!(
        *game == restored,
        "save/load preserves the feeding decision"
    );
    let once = game.clone();
    assert_eq!(game.apply("interaction-feed", command).unwrap(), accepted);
    assert!(*game == once, "an accepted Feed retry preserves the game");

    for _ in 0..100 {
        if game
            .feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
        {
            break;
        }
        // Resume at every payment boundary and body, not only at the decision.
        restored = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let command = continuation(game);
        apply(game, command.clone());
        apply(&mut restored, command);
        assert!(
            *game == restored,
            "save/load preserves the feeding decision"
        );
    }
    assert!(
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
    );
    let bodies: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.actor == Some(0)
                && event.operation.target == "family-feed"
                && event.boundary.is_none()
        })
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(
        bodies[0].result,
        Some(LifecycleResult::Feeding {
            required: expected_required,
            paid: food,
            begging: expected_begging,
        })
    );
    if food > 0 {
        assert!(game.state.lifecycle_trace.iter().any(|event| {
            event.actor == Some(0)
                && event.operation.target == "goods-pay"
                && event.boundary.is_none()
                && event.result
                    == Some(LifecycleResult::Payment {
                        goods: goods(&[(Good::Food, food)]),
                    })
        }));
    }
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == checkpoint.state,
        "Undo restores the feeding checkpoint"
    );
    assert!(
        restored.record() == checkpoint.record(),
        "Undo restores the prior public record"
    );
}

#[test]
fn o_vagabond_can_keep_convertible_goods_and_mendicant_keeps_prior_begging() {
    let mut game = fixture(
        &[
            CardId::LovableVagabond,
            CardId::Mendicant,
            CardId::Fireplace2,
        ],
        &[],
        goods(&[
            (Good::Food, 2),
            (Good::Clay, 2),
            (Good::Grain, 1),
            (Good::Vegetable, 1),
            (Good::Sheep, 1),
        ]),
    );
    game.state.players[0].begging = 2;
    game.state.players[0].housing = livestock::recommend_housing(
        &game.effective_animal_capacities(0),
        &game.state.players[0].inventory,
    )
    .unwrap()
    .placements;
    end_work(&mut game, 4);
    until(&mut game, owner_feeds);
    let legal = game.legal_actions();
    for good in [Good::Grain, Good::Vegetable] {
        assert!(legal.contains(&Command::ConvertRaw {
            player: 0,
            good,
            amount: 1,
        }));
    }
    assert!(legal.iter().any(|command| {
        matches!(
            command,
            Command::ConvertCard {
                player: 0,
                card: CardId::Fireplace2,
                ..
            }
        )
    }));
    pay_and_resume(&mut game, 2, 4, 1);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Grain, 1), (Good::Vegetable, 1), (Good::Sheep, 1)])
    );
    assert_eq!(game.state.players[0].begging, 3);
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| { matches!(event.result, Some(LifecycleResult::BeggingDiscard { .. })) })
    );
}

#[test]
fn o_vagabond_checks_food_received_from_house_goat_before_the_feed_choice() {
    for (paid, expected_begging, remaining) in [(0, 4, 1), (1, 2, 0)] {
        let mut game = fixture(
            &[CardId::LovableVagabond, CardId::HouseGoat],
            &[],
            Inventory::new(),
        );
        end_work(&mut game, 4);
        until(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::HouseGoat)
            })
        });
        assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "harvest-feeding");
        assert_eq!(timing.boundary, Boundary::During);
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::HouseGoat)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        until(&mut game, owner_feeds);
        assert_eq!(game.feeding_observation().unwrap().available_food, 1);
        pay_and_resume(&mut game, paid, 4, expected_begging);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            remaining
        );
        assert_eq!(game.state.players[0].begging, expected_begging);
    }
}

#[test]
fn o_vagabond_cook_and_newborn_keep_the_reed_hut_residents_food_requirement() {
    for (cook, required, expected_begging) in [(false, 7, 2), (true, 6, 1)] {
        let mut owned = vec![CardId::LovableVagabond];
        if cook {
            owned.push(CardId::Cook);
        }
        let mut game = fixture(
            &owned,
            &[CardId::ReedHut],
            goods(&[(Good::Food, 4), (Good::Wood, 1), (Good::Reed, 4)]),
        );
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        let play = game
            .card_choices_for_card_at(0, "starting_player", CardId::ReedHut)
            .into_iter()
            .next()
            .unwrap();
        apply(&mut game, play);
        until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        let resident = game.state.players[0].reed_hut_resident.clone();
        assert!(
            resident.is_some(),
            "the Reed Hut play creates its separate person"
        );
        game.state.round = 14;
        game.state.current_player = Some(0);
        set_current_round_space_for_test(&mut game, "family_growth_without_room");
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "family_growth_without_room".into(),
            },
        );
        until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::FamilyGrowthChoice)
        });
        apply(
            &mut game,
            Command::ChooseFamilyGrowthDestination {
                player: 0,
                destination: FamilyGrowthDestination::Supply,
            },
        );
        until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].workers.len(), 3);
        assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
        assert_eq!(game.state.players[0].reed_hut_resident, resident);
        assert!(game.state.trace.iter().any(|event| {
            event.stage == Stage::FamilyGrowBody
                && event.family.as_ref().is_some_and(|fact| {
                    fact.newborn_workers == vec![2]
                        && fact.reed_hut_admission.is_none()
                        && fact.origin == FamilyGrowthOrigin::ActionSpace
                })
        }));
        end_work(&mut game, 14);
        until(&mut game, owner_feeds);
        pay_and_resume(&mut game, 4, required, expected_begging);
        assert_eq!(game.state.players[0].begging, expected_begging);
        assert!(game.state.players[0].newborns.is_empty());
        assert!(game.state.players[0].reed_hut_resident.is_some());
    }
}
