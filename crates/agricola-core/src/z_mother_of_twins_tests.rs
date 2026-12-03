//! A paid growth amendment creates two newborns in one operation.
use super::*;
use rounds::LifecycleEffect;
#[test]
fn z_mother_of_twins_printed_definition_is_a_normal_one_player_occupation() {
    let card =
        cards::card(CardId::try_from(103336).unwrap()).expect("Mother of Twins must execute");
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("z-twins-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..500 {
        if stop(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|c| c.execution == abilities::Execution::Mandatory)
                .map(|c| Command::ChooseEffect {
                    player: timing.player,
                    key: c.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: timing.player,
                })
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded twins continuation");
}
fn fixture(room: bool, extra: &[CardId], activate_extra: bool) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = std::iter::once(CardId::MotherOfTwins)
        .chain(extra.iter().copied())
        .collect();
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 20), (Good::Wood, 5), (Good::Reed, 2)]);
    if room {
        let cell = game.state.players[0].farm.legal_room_cells()[0];
        let (farm, cost) = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Build {
                rooms: vec![cell],
                stables: vec![],
            })
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
        game.state.players[0].farm = farm;
    }
    for card in std::iter::once(CardId::MotherOfTwins)
        .chain(extra.iter().copied().filter(|_| activate_extra))
    {
        let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
        let ready = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                fee,
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &ready.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(ready, activation)
            .unwrap();
    }
    game
}
fn twins_key(game: &Game) -> Option<BoundaryKey> {
    game.timing_observation().and_then(|t| {
        t.choices
            .into_iter()
            .find(|c| c.source_card == CardId::MotherOfTwins)
            .map(|c| c.key)
    })
}
fn growth_choice(game: &mut Game, space: &str) {
    game.state.round = 14;
    if !game.state.spaces.iter().any(|s| s.id == space) {
        game.state.spaces.push(round_space(space));
    }
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        },
    );
    until(game, |g| {
        twins_key(g).is_some()
            || g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::FamilyGrowAfter)
    });
}
fn choose_twins(game: &mut Game) {
    let key = twins_key(game).expect("eligible Food3 twins");
    apply(game, Command::ChooseEffect { player: 0, key });
}
fn facts(game: &Game) -> Vec<&FamilyGrowthFact> {
    game.state
        .trace
        .iter()
        .filter(|e| e.stage == Stage::FamilyGrowBody)
        .filter_map(|e| e.family.as_ref())
        .collect()
}
#[test]
fn z_mother_of_twins_one_room_payment_creates_two_in_one_growth_and_preserves_minor() {
    let mut game = fixture(true, &[], false);
    let food = game.state.players[0].inventory[&Good::Food];
    growth_choice(&mut game, "family_growth_then_minor");
    assert_eq!(game.state.players[0].workers.len(), 2);
    choose_twins(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food);
    assert!(
        game.state
            .pending
            .as_ref()
            .unwrap()
            .growth_amendment
            .is_none()
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 3);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2, 3]));
    assert_eq!(facts(&game).len(), 1);
    assert_eq!(facts(&game)[0].newborn_workers, vec![2, 3]);
    assert!(facts(&game)[0].requires_room);
    assert!(game.state.pending.as_ref().unwrap().progress.may_minor());
    assert_eq!(game.state.lifecycle_trace.iter().filter(|e| e.boundary.is_none() && matches!(&e.subject, Some(LifecycleSubject::AbilityPayment {source, ..}) if source.card() == CardId::MotherOfTwins)).count(), 1);
}
#[test]
fn z_mother_of_twins_decline_and_insufficient_food_keep_single_growth() {
    for food in [2, 3] {
        let mut game = fixture(true, &[], false);
        game.state.players[0].inventory.insert(Good::Food, food);
        growth_choice(&mut game, "family_growth_then_minor");
        assert_eq!(twins_key(&game).is_some(), food == 3);
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].workers.len(), 3);
        assert_eq!(game.state.players[0].inventory[&Good::Food], food);
        assert_eq!(facts(&game).len(), 1);
        assert_eq!(facts(&game)[0].newborn_workers, vec![2]);
    }
}
#[test]
fn z_mother_of_twins_at_four_people_preserves_five_person_limit() {
    let mut game = fixture(false, &[], false);
    game.state.players[0].workers.resize(4, None);
    growth_choice(&mut game, "family_growth_without_room");
    assert!(twins_key(&game).is_none());
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 5);
    assert_eq!(facts(&game)[0].newborn_workers, vec![4]);
}
#[test]
fn z_mother_of_twins_payment_body_rechecks_source_growth_and_food_atomically() {
    let mut game = fixture(true, &[], false);
    growth_choice(&mut game, "family_growth_then_minor");
    choose_twins(&mut game);
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|s| s.event.boundary.is_none() && matches!(&s.effect, LifecycleEffect::PayAbility {source, ..} if source.card() == CardId::MotherOfTwins))
    });
    for fault in 0..4 {
        let mut invalid = game.clone();
        match fault {
            0 => {
                invalid.state.card_table =
                    card_table::CardTable::new(std::array::from_fn(|_| vec![])).unwrap()
            }
            1 => invalid.state.players[0].workers.resize(4, None),
            2 => {
                invalid.state.players[0].inventory.insert(Good::Food, 2);
            }
            3 => invalid.state.pending.as_mut().unwrap().family_event_id = Some(999999),
            _ => unreachable!(),
        }
        let before = invalid.clone();
        let result = invalid.apply("stale-twins-body", Command::Advance);
        assert!(
            result.is_err(),
            "fault {fault}: {result:?}; front {:?}",
            before.state.lifecycle.front()
        );
        assert_eq!(invalid, before);
    }
}
#[test]
fn z_mother_of_twins_adoptive_parents_can_adopt_each_newborn() {
    let mut game = fixture(true, &[CardId::AdoptiveParents], true);
    let food = game.state.players[0].inventory[&Good::Food];
    growth_choice(&mut game, "family_growth_then_minor");
    choose_twins(&mut game);
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::AdoptiveParents)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::AdoptiveParents)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::AdoptNewborns {
                workers: vec![2, 3],
            },
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].newborns.is_empty());
    for worker in [2, 3] {
        assert!(game.worker_availability(0, worker).unwrap().is_available());
    }
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 5);
    assert_eq!(facts(&game).len(), 1);
}
#[test]
fn z_mother_of_twins_lover_card_growth_remains_one_operation_without_room() {
    let mut game = fixture(false, &[CardId::Lover], false);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    let command = game
        .card_choices_for_card_at(0, "occupation", CardId::Lover)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, command);
    until(&mut game, |g| twins_key(g).is_some());
    choose_twins(&mut game);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(facts(&game).len(), 1);
    assert_eq!(facts(&game)[0].newborn_workers, vec![2, 3]);
    assert!(!facts(&game)[0].requires_room);
    assert_eq!(
        &game.state.players[0].workers[2..],
        &[Some("occupation".into()), Some("occupation".into())]
    );
}
#[test]
fn z_mother_of_twins_village_beauty_grows_two_at_home_without_an_extra_minor() {
    let mut game = fixture(true, &[CardId::VillageBeauty], true);
    let key = game
        .during_ability_sources()
        .into_iter()
        .find(|(_, card, _)| *card == CardId::VillageBeauty)
        .unwrap()
        .2;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| twins_key(g).is_some());
    choose_twins(&mut game);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers, vec![None, None, None, None]);
    assert_eq!(facts(&game).len(), 1);
    assert_eq!(
        facts(&game)[0].origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::VillageBeauty
        }
    );
}

#[test]
fn z_mother_of_twins_wet_nurse_single_child_uses_original_room_quota() {
    let mut game = fixture(false, &[CardId::WetNurse], true);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    let command = game.legal_actions().into_iter().find(|c| matches!(c, Command::ChooseFarm {plan: farm::FarmPlan::Build {rooms, stables}, ..} if rooms.len() == 1 && stables.is_empty())).unwrap();
    apply(&mut game, command);
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::WetNurse))
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::WetNurse)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::GrowFamily { count: 1 },
        },
    );
    until(&mut game, |g| twins_key(g).is_some());
    choose_twins(&mut game);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(facts(&game).len(), 1);
    assert_eq!(facts(&game)[0].newborn_workers, vec![2, 3]);
    assert_eq!(
        facts(&game)[0].origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::WetNurse
        }
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], 16);
    assert_eq!(
        &game.state.players[0].workers[2..],
        &[
            Some("build_rooms_or_stables".into()),
            Some("build_rooms_or_stables".into())
        ]
    );
}
#[test]
fn z_mother_of_twins_midwife_reacts_once_to_one_growth_with_two_children() {
    let mut game = fixture(true, &[], false);
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::MotherOfTwins];
    hands[1] = vec![CardId::Midwife];
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    for (player, card) in [(0, CardId::MotherOfTwins), (1, CardId::Midwife)] {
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
    growth_choice(&mut game, "family_growth_then_minor");
    choose_twins(&mut game);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&5));
    assert_eq!(facts(&game).len(), 1);
}

#[test]
fn z_mother_of_twins_normal_deal_lover_save_retry_undo_and_public_record() {
    use crate::z_village_beauty_tests::{normal_turn, normal_until, place};
    let mut game = (0..4096)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::K, Deck::Z]).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::MotherOfTwins) && hand.contains(&CardId::Lover)).then_some(game)
        })
        .expect("bounded normal K/Z seed with Twins and Lover");
    place(&mut game, 0, "day_laborer");
    normal_until(&mut game, |g| normal_turn(g, 1));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    let card = game
        .card_choices_for_card_at(0, "occupation", CardId::MotherOfTwins)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, card);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    normal_until(&mut game, |g| normal_turn(g, 2));
    place(&mut game, 0, "day_laborer");
    normal_until(&mut game, |g| normal_turn(g, 2));
    place(&mut game, 1, "forest");
    normal_until(&mut game, |g| normal_turn(g, 3));
    place(&mut game, 0, "day_laborer");
    normal_until(&mut game, |g| normal_turn(g, 3));
    let before = game.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    let card = game
        .card_choices_for_card_at(0, "occupation", CardId::Lover)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, card);
    until(&mut game, |g| twins_key(g).is_some());
    let command = Command::ChooseEffect {
        player: 0,
        key: twins_key(&game).unwrap(),
    };
    let accepted = game.apply("normal-twins", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("normal-twins", command).unwrap(), accepted);
    assert!(game == once);
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.growth_amendment.is_some())
    });
    assert_eq!(
        game.state.players[0].workers.len(),
        2,
        "payment precedes birth"
    );
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for current in [&mut game, &mut restored] {
        until(current, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
    }
    assert!(game == restored);
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == before.state,
        "Undo restores the originating Lover action"
    );
    assert_eq!(restored.record(), before.record());
    assert!(restored.record().replay().unwrap().game().state == restored.state);
    normal_until(&mut game, |g| normal_turn(g, 4));
    game.validate().unwrap();
    for worker in [2, 3] {
        assert!(game.worker_availability(0, worker).unwrap().is_available());
    }
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "public replay preserves one two-newborn operation"
    );
}

fn three_family_with_reed_hut(extra: &[CardId]) -> Game {
    let cards: Vec<_> = std::iter::once(CardId::ReedHut)
        .chain(extra.iter().copied())
        .collect();
    let mut game = fixture(false, &cards, false);
    game.state.players[0].inventory =
        goods(&[(Good::Food, 20), (Good::Wood, 20), (Good::Reed, 20)]);
    for _ in 0..2 {
        let cell = game.state.players[0].farm.legal_room_cells()[0];
        let (farm, cost) = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Build {
                rooms: vec![cell],
                stables: vec![],
            })
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
        game.state.players[0].farm = farm;
    }
    game.state.players[0].workers.resize(3, None);
    for card in cards {
        let ready = game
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
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &ready.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        let farm = game.card_farm_facts(0);
        game.state
            .card_table
            .commit_play_with_farm(ready, activation, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
        if card == CardId::ReedHut {
            game.state.players[0].reed_hut_resident = Some(ReedHutResident {
                activation_event_id: activation,
                space: None,
            });
        }
    }
    game
}

#[test]
fn z_mother_of_twins_reed_hut_supply_suppresses_twins_but_admission_uses_five_discs() {
    for destination in [
        FamilyGrowthDestination::Supply,
        FamilyGrowthDestination::ReedHutResident,
    ] {
        let mut game = three_family_with_reed_hut(&[]);
        let resident = game.state.players[0].reed_hut_resident.clone();
        let food = game.state.players[0].inventory[&Good::Food];
        crate::set_current_round_space_for_test(&mut game, "family_growth_without_room");
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "family_growth_without_room".into(),
            },
        );
        until(&mut game, |g| {
            g.state.lifecycle.is_empty()
                && g.state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::FamilyGrowthChoice)
        });
        assert_eq!(
            game.pending_growth_destinations(game.state.pending.as_ref().unwrap()),
            vec![
                FamilyGrowthDestination::Supply,
                FamilyGrowthDestination::ReedHutResident
            ]
        );
        apply(
            &mut game,
            Command::ChooseFamilyGrowthDestination {
                player: 0,
                destination,
            },
        );
        until(&mut game, |g| {
            twins_key(g).is_some()
                || g.state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::FamilyGrowAfter)
        });
        assert_eq!(
            twins_key(&game).is_some(),
            destination == FamilyGrowthDestination::ReedHutResident
        );
        if destination == FamilyGrowthDestination::ReedHutResident {
            choose_twins(&mut game);
        }
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].people().len(), 5);
        assert_eq!(facts(&game).len(), 1);
        match destination {
            FamilyGrowthDestination::Supply => {
                assert_eq!(game.state.players[0].workers.len(), 4);
                assert_eq!(game.state.players[0].reed_hut_resident, resident);
                assert_eq!(game.state.players[0].inventory[&Good::Food], food);
                assert_eq!(facts(&game)[0].newborn_workers, vec![3]);
                assert!(facts(&game)[0].reed_hut_admission.is_none());
            }
            FamilyGrowthDestination::ReedHutResident => {
                assert_eq!(game.state.players[0].workers.len(), 5);
                assert!(game.state.players[0].reed_hut_resident.is_none());
                assert_eq!(game.state.players[0].inventory[&Good::Food], food - 3);
                assert_eq!(facts(&game)[0].newborn_workers, vec![3, 4]);
                assert!(facts(&game)[0].reed_hut_admission.is_some());
            }
            FamilyGrowthDestination::Backyard { .. }
            | FamilyGrowthDestination::FieldShelter { .. }
            | FamilyGrowthDestination::CountryDoctor { .. } => {
                unreachable!("fixture has no optional growth destination")
            }
        }
    }
}

#[test]
fn z_mother_of_twins_workerless_village_beauty_cannot_admit_a_reed_hut_resident() {
    let mut game = three_family_with_reed_hut(&[CardId::VillageBeauty]);
    let resident = game.state.players[0].reed_hut_resident.clone();
    let key = game
        .during_ability_sources()
        .into_iter()
        .find(|(_, card, _)| *card == CardId::VillageBeauty)
        .unwrap()
        .2;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FamilyGrowthChoice)
    });
    assert_eq!(
        game.pending_growth_destinations(game.state.pending.as_ref().unwrap()),
        vec![FamilyGrowthDestination::Supply]
    );
    until(&mut game, |g| {
        twins_key(g).is_some()
            || g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FamilyGrowAfter)
    });
    assert!(
        twins_key(&game).is_none(),
        "workerless growth has only one supply disc"
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(game.state.players[0].people().len(), 5);
    assert_eq!(game.state.players[0].reed_hut_resident, resident);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 17);
    assert_eq!(facts(&game).len(), 1);
    assert_eq!(facts(&game)[0].newborn_workers, vec![3]);
    assert!(facts(&game)[0].reed_hut_admission.is_none());
}
