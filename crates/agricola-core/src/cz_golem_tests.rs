use super::*;
use crate::rounds::LifecycleEffect;
use crate::stored_goods::{StoredGoodAction, StoredGoodChange};

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("cz-golem-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

#[track_caller]
fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("rejected-golem", command).is_err());
    assert_eq!(*game, before, "rejection must preserve the complete game");
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.timing_frames.is_empty()
}

fn ready(game: &Game, round: u8, player: usize) -> bool {
    settled(game)
        && game.state.round == round
        && game.state.phase == Phase::Work
        && game.state.current_player == Some(player)
}

fn action_choice(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game.timing_observation().is_none()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
}

fn effect_key(game: &Game, card: CardId) -> Option<(usize, BoundaryKey)> {
    game.timing_observation().and_then(|timing| {
        timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .map(|choice| (timing.player, choice.key))
    })
}

fn choose_effect(game: &mut Game, card: CardId) {
    let (player, key) = effect_key(game, card).expect("expected card reaction");
    apply(game, Command::ChooseEffect { player, key });
}

fn person_command(worker: WorkerRef, space: &str) -> Command {
    match worker {
        WorkerRef::Family { index } => Command::Place {
            player: 0,
            worker: index,
            space: space.into(),
        },
        WorkerRef::Guest { index } => Command::PlaceGuest {
            player: 0,
            guest: index,
            space: space.into(),
        },
        WorkerRef::ReedHut => Command::PlaceReedHut {
            player: 0,
            space: space.into(),
        },
    }
}

// These fixtures inject the hand and starting stock. Subsequent placements,
// payments, fuel, reactions and action bodies use their ordinary command paths.
fn activate(game: &mut Game, player: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            game.card_play_conditions(player, fee),
            game.state.round,
        )
        .unwrap();
    farm_actions::pay_inventory(
        &mut game.state.players[player].inventory,
        &prepared.quote().pay,
    )
    .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    game.create_card_action_space(player, card, event).unwrap();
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
        return;
    }
    if let Some(feeding) = game.feeding_observation() {
        apply(
            game,
            Command::Feed {
                player: feeding.player,
                food: feeding.available_food.min(feeding.required),
            },
        );
        return;
    }
    if let Some(housing) = game.housing_observation() {
        apply(
            game,
            Command::ChooseHousing {
                player: housing.player,
                plan: housing.recommended,
            },
        );
        return;
    }
    if let Some(breeding) = game.breeding_observation() {
        let command = game
            .breeding_choices(breeding.player)
            .into_iter()
            .next()
            .unwrap();
        apply(game, command);
        return;
    }
    if game.state.lifecycle.is_empty() {
        if let Some(pending) = &game.state.pending {
            if pending.stage == Stage::ActionChoice {
                let player = pending.player;
                let command = match pending.space.as_str() {
                    "plow_field" => Command::ChooseFarm {
                        wood_substitution: None,
                        construction_payment: None,
                        player,
                        plan: farm::FarmPlan::Plow {
                            source: PlowSource::Ordinary,
                            cells: vec![game.state.players[player].farm.legal_field_cells()[0]],
                        },
                        room_costs: vec![],
                        renovation_cost: None,
                        wood_carver: None,
                        decline_hedge_keeper: false,
                    },
                    "p5_build_room_or_traveling_players" => {
                        Command::ChooseTravelingPlayers { player }
                    }
                    _ => Command::FinishAction { player },
                };
                apply(game, command);
                return;
            }
        } else if game.state.phase == Phase::Work {
            if game.active_work_movement_window().is_some() {
                apply(
                    game,
                    Command::FinishWorkMovements {
                        player: game.state.current_player.unwrap(),
                    },
                );
                return;
            }
            let player = game.state.current_player.unwrap();
            let worker = game.state.players[player]
                .people()
                .into_iter()
                .find(|&worker| {
                    game.person_availability(player, worker)
                        .unwrap()
                        .is_available()
                })
                .unwrap();
            for space in [
                "day_laborer",
                "fishing",
                "reed_bank",
                "clay_pit",
                "p5_wood_4",
                "p5_clay_3",
                "forest",
                "grain_seeds",
                "p5_reed_stone_wood",
                "p5_build_room_or_traveling_players",
                "plow_field",
            ] {
                if !game.space_occupants(space).is_empty() {
                    continue;
                }
                let command = match worker {
                    WorkerRef::Family { index } => Command::Place {
                        player,
                        worker: index,
                        space: space.into(),
                    },
                    WorkerRef::Guest { index } => Command::PlaceGuest {
                        player,
                        guest: index,
                        space: space.into(),
                    },
                    WorkerRef::ReedHut => Command::PlaceReedHut {
                        player,
                        space: space.into(),
                    },
                };
                if game
                    .apply(&format!("golem-filler-{}", game.ledger.len()), command)
                    .is_ok()
                {
                    return;
                }
            }
            panic!("no filler action for player {player}");
        }
    }
    apply(game, Command::Advance);
}

#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..2_000 {
        if stop(game) {
            return;
        }
        progress(game);
    }
    panic!(
        "bounded Golem continuation: round {}, {:?}, {:?}",
        game.state.round, game.state.phase, game.state.pending
    );
}

fn fixture(
    round: u8,
    active: &[CardId],
    extra: &[CardId],
    foreign: &[CardId],
    cost: CostChoice,
) -> Game {
    fixture_with_occupation_pile(round, active, extra, foreign, cost, vec![])
}

fn fixture_with_occupation_pile(
    round: u8,
    active: &[CardId],
    extra: &[CardId],
    foreign: &[CardId],
    cost: CostChoice,
    remaining_occupations: Vec<CardId>,
) -> Game {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::from_deal(setup::DealtCards {
        hands: [
            std::iter::once(CardId::Golem)
                .chain(active.iter().copied())
                .chain(extra.iter().copied())
                .collect(),
            foreign.to_vec(),
            vec![],
            vec![],
            vec![],
        ],
        remaining_occupations,
    })
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 40),
            (Good::Wood, 40),
            (Good::Reed, 30),
            (Good::Clay, 40),
            (Good::Stone, 20),
        ]);
    }
    activate(&mut game, 0, CardId::CookingHearth4);
    for &card in active {
        activate(&mut game, 0, card);
    }
    for &card in foreign {
        activate(&mut game, 1, card);
    }
    until(&mut game, |game| ready(game, round, 0));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, action_choice);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Golem,
            cost,
        },
    );
    until(&mut game, settled);
    game
}

fn fueled_with(active: &[CardId], extra: &[CardId], foreign: &[CardId]) -> Game {
    let mut game = fixture(1, active, extra, foreign, CostChoice::Resources);
    until(&mut game, |game| ready(game, 2, 0));
    game
}

fn fueled() -> Game {
    fueled_with(&[], &[], &[])
}

fn fueled_growth(active: &[CardId], extra: &[CardId], foreign: &[CardId]) -> Game {
    let mut game = fixture(4, active, extra, foreign, CostChoice::Resources);
    let growth = game
        .round_order
        .iter()
        .position(|space| space == "family_growth_then_minor")
        .unwrap();
    assert!((4..=6).contains(&growth), "growth belongs to stage two");
    game.round_order.swap(4, growth);
    until(&mut game, |game| ready(game, 5, 0));
    game
}

fn expose(game: &mut Game, space: &str) {
    set_current_round_space_for_test(game, space);
}

fn add_rooms(game: &mut Game, total: usize) {
    while game.state.players[0].farm.room_count() < total {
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
}

fn ordinary_uses(game: &Game, start: usize) -> Vec<&TraceEntry> {
    game.state.trace[start..]
        .iter()
        .filter(|entry| {
            entry.stage == Stage::ActionUseAfter
                && entry
                    .action_use
                    .as_ref()
                    .is_some_and(|fact| fact.placement.is_some())
        })
        .collect()
}

fn births(game: &Game, start: usize) -> Vec<&TraceEntry> {
    game.state.trace[start..]
        .iter()
        .filter(|entry| entry.stage == Stage::FamilyGrowBody)
        .collect()
}

fn fuel_body(game: &Game) -> bool {
    game.state.lifecycle.front().is_some_and(|step| {
        step.event.boundary.is_none()
            && matches!(
                step.effect,
                LifecycleEffect::ChangeStoredGood {
                    change: StoredGoodChange::RoundFuel { .. },
                    ..
                }
            )
    })
}

fn refill_body(game: &Game) -> bool {
    game.state.lifecycle.front().is_some_and(|step| {
        step.event.boundary.is_none()
            && matches!(step.effect, LifecycleEffect::RefillGolemAction { .. })
    })
}

#[test]
fn cz_golem_printed_identity_cost_prerequisite_and_point() {
    assert_eq!(CardId::try_from(107020).unwrap(), CardId::Golem);
    let definition = cards::card(CardId::Golem).unwrap();
    assert_eq!(definition.kind, cards::CardKind::MinorImprovement);
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Clay, 2)])
        }
    );
    assert_eq!(definition.printed_points, 1);
    assert_eq!(cards::metadata(CardId::Golem).deck, Some(Deck::Cz));
    let group = cards::ImprovementGroup::OvenOrCookingHearth;
    for card in [
        CardId::ClayOven,
        CardId::StoneOven,
        CardId::CookingHearth4,
        CardId::CookingHearth5,
    ] {
        assert!(group.contains(card));
    }
    for card in [CardId::Fireplace2, CardId::Fireplace3] {
        assert!(!group.contains(card));
    }
    let mut table = CardTable::new([vec![CardId::Golem], vec![], vec![], vec![], vec![]]).unwrap();
    let stock = goods(&[(Good::Clay, 20), (Good::Stone, 20)]);
    let fireplace = table
        .prepare_play(
            0,
            CardId::Fireplace2,
            &stock,
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    table.commit_play(fireplace, 700).unwrap();
    assert!(
        table
            .prepare_play(0, CardId::Golem, &stock, CostChoice::Resources, None, 1)
            .is_err()
    );
    let oven = table
        .prepare_play(0, CardId::ClayOven, &stock, CostChoice::Resources, None, 1)
        .unwrap();
    table.commit_play(oven, 701).unwrap();
    assert!(
        table
            .prepare_play(0, CardId::Golem, &stock, CostChoice::Resources, None, 1)
            .is_ok()
    );
}

#[test]
fn cz_golem_minor_cooking_hearth_and_current_oven_members_offer_actual_card_choice() {
    for equipment in [
        CardId::MinorCookingHearth,
        CardId::WoodFiredOven,
        CardId::BakersOven,
    ] {
        let mut game = Game::new(41, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![CardId::Golem, equipment],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory =
            goods(&[(Good::Clay, 20), (Good::Wood, 20), (Good::Stone, 20)]);
        let cost = if equipment == CardId::MinorCookingHearth {
            activate(&mut game, 0, CardId::Fireplace2);
            CostChoice::ReturnImprovement {
                card: CardId::Fireplace2,
            }
        } else if equipment == CardId::BakersOven {
            activate(&mut game, 0, CardId::ClayOven);
            CostChoice::ReturnImprovement {
                card: CardId::ClayOven,
            }
        } else {
            CostChoice::Resources
        };
        let ready = game
            .state
            .card_table
            .prepare_play(
                0,
                equipment,
                &game.state.players[0].inventory,
                cost,
                None,
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &ready.quote().pay)
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, event).unwrap();
        assert!(
            cards::ImprovementGroup::OvenOrCookingHearth.contains(equipment),
            "{equipment:?} satisfies the printed requisite"
        );
        apply(
            &mut game,
            person_command(WorkerRef::Family { index: 0 }, "starting_player"),
        );
        until(&mut game, action_choice);
        let command = Command::ChooseCard {
            player: 0,
            card: CardId::Golem,
            cost: CostChoice::Resources,
        };
        assert!(
            game.legal_actions().contains(&command),
            "sole {equipment:?} must offer Golem"
        );
        apply(&mut game, command);
        until(&mut game, settled);
        assert_eq!(
            game.golem_paid_clay(game.stored_good_source(0, CardId::Golem).unwrap()),
            2
        );
    }
}

#[test]
fn cz_golem_actual_zero_one_two_paid_clay_schedule_exactly_zero_one_two_following_rounds() {
    for expected in 0..=2 {
        let active: &[CardId] = match expected {
            0 => &[CardId::Bricklayer, CardId::Environmentalist],
            1 => &[CardId::Bricklayer],
            _ => &[],
        };
        let cost = if expected == 0 {
            CostChoice::ResourceSubstitution {
                source: CardId::Environmentalist,
                from: Good::Clay,
                to: Good::Wood,
                base: Box::new(CostChoice::Resources),
            }
        } else {
            CostChoice::Resources
        };
        let mut game = fixture(1, active, &[], &[], cost);
        let source = game.stored_good_source(0, CardId::Golem).unwrap();
        assert_eq!(game.golem_paid_clay(source), expected);
        assert_eq!(game.stored_good_remaining(source, Good::Clay), expected);
        assert!(!game.legal_actions_for(0).unwrap().iter().any(|command| matches!(command, Command::UseStoredGood { source: actual, .. } if *actual == source)));
        for round in 2..=4 {
            until(&mut game, |game| ready(game, round, 0));
            let payments: Vec<_> = game.state.lifecycle_trace.iter().filter(|entry| entry.boundary.is_none() && matches!(entry.result, Some(LifecycleResult::StoredGoodChange { source: actual, change: StoredGoodChange::RoundFuel { .. }, .. }) if actual == source)).collect();
            assert_eq!(payments.len(), expected.min(u32::from(round - 1)) as usize);
            assert_eq!(
                game.stored_good_remaining(source, Good::Clay),
                expected.saturating_sub(u32::from(round - 1))
            );
            for payment in payments {
                assert!(matches!(
                    payment.subject,
                    Some(LifecycleSubject::StoredGoodPayment {
                        from: GoodsSource::CardStock {
                            card: CardId::Golem,
                            ..
                        },
                        to: GoodsSource::GeneralStock,
                        good: Good::Clay,
                        amount: 1,
                        ..
                    })
                ));
            }
            let start = game.state.trace.len();
            apply(
                &mut game,
                person_command(WorkerRef::Family { index: 0 }, "forest"),
            );
            until(&mut game, settled);
            assert_eq!(
                ordinary_uses(&game, start).len(),
                if u32::from(round - 1) <= expected {
                    2
                } else {
                    1
                }
            );
        }
    }
}

#[test]
fn cz_golem_fuel_body_is_idempotent_and_rejects_injected_lost_source_without_spending() {
    let mut game = fixture(1, &[], &[], &[], CostChoice::Resources);
    until(&mut game, fuel_body);
    let source = game.stored_good_source(0, CardId::Golem).unwrap();
    let inventory = game.state.players[0].inventory.clone();
    let mut stale = game.clone();
    stale.state.card_table = CardTable::default();
    reject(&mut stale, Command::Advance);
    let response = game.apply("golem-fuel-body", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("golem-fuel-body", Command::Advance).unwrap(),
        response
    );
    assert_eq!(game, once);
    assert_eq!(game.stored_good_remaining(source, Good::Clay), 1);
    assert_eq!(game.state.players[0].inventory, inventory);
    reject(
        &mut game,
        Command::UseStoredGood {
            player: 0,
            source,
            action: StoredGoodAction::Withdraw { amount: 1 },
        },
    );
}

#[test]
fn cz_golem_one_physical_person_two_fresh_action_causes_and_actual_refill_retry_undo() {
    let mut game = fueled();
    let before = game.state.clone();
    let worker = WorkerRef::Family { index: 0 };
    let identity = game.worker_identity(0, worker).unwrap();
    let start = game.state.trace.len();
    let original = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "forest")
        .unwrap()
        .accumulation[&Good::Wood];
    let wood = game.state.players[0].inventory[&Good::Wood];
    apply(&mut game, person_command(worker, "forest"));
    until(&mut game, refill_body);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let response = game.apply("golem-refill-body", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("golem-refill-body", Command::Advance).unwrap(),
        response
    );
    assert_eq!(game, once);
    assert_eq!(
        restored
            .apply("golem-refill-body", Command::Advance)
            .unwrap(),
        response
    );
    until(&mut game, settled);
    until(&mut restored, settled);
    assert_eq!(
        game, restored,
        "fixture serialization must preserve continuation"
    );
    let trace = &game.state.trace[start..];
    assert_eq!(
        trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
            .count(),
        1
    );
    let uses = ordinary_uses(&game, start);
    assert_eq!(uses.len(), 2);
    assert_ne!(
        uses[0].operation.as_ref().unwrap().event_id,
        uses[1].operation.as_ref().unwrap().event_id
    );
    assert_ne!(uses[0].action_cause, uses[1].action_cause);
    assert_eq!(uses[0].work_turn, uses[1].work_turn);
    assert!(uses.iter().all(|entry| entry.actor == 0
        && entry.action_use.as_ref().unwrap().placement.unwrap().worker == worker));
    assert_eq!(game.worker_identity(0, worker), Some(identity));
    let takes: Vec<_> = trace
        .iter()
        .filter(|entry| entry.stage == Stage::GoodsTakeBody)
        .collect();
    assert_eq!(takes.len(), 2);
    assert_ne!(takes[0].operation, takes[1].operation);
    assert_eq!(takes[0].goods[0].goods, goods(&[(Good::Wood, original)]));
    assert_eq!(takes[1].goods[0].goods, goods(&[(Good::Wood, 3)]));
    assert_eq!(
        game.state.players[0].inventory[&Good::Wood],
        wood + original + 3
    );
    let refills: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|entry| {
            entry.boundary.is_none()
                && matches!(entry.result, Some(LifecycleResult::GolemRefill { .. }))
        })
        .collect();
    assert_eq!(refills.len(), 1);
    assert_eq!(refills[0].action_cause, takes[0].action_cause);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn cz_golem_injected_stale_first_action_fuel_and_person_reject_refill_atomically() {
    let mut game = fueled();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "forest"),
    );
    until(&mut game, refill_body);
    for invalidation in 0..3 {
        let mut stale = game.clone();
        if let LifecycleEffect::RefillGolemAction { repeat, .. } =
            &mut stale.state.lifecycle.front_mut().unwrap().effect
        {
            match invalidation {
                0 => repeat.first_action_event_id += 1,
                1 => repeat.fuel_event_id += 1,
                2 => repeat.person = WorkerIdentity::Family { index: 1 },
                _ => unreachable!(),
            }
        } else {
            unreachable!();
        }
        reject(&mut stale, Command::Advance);
        assert!(
            stale.validate().is_err(),
            "injected administrative snapshot must not replay"
        );
    }
}

#[test]
fn cz_golem_growth_requires_two_live_vacancies_and_physical_family_discs() {
    for (rooms, family, legal) in [(3, 2, false), (4, 2, true), (5, 4, false)] {
        let mut game = fueled_growth(&[], &[], &[]);
        add_rooms(&mut game, rooms);
        game.state.players[0].workers.resize(family, None);
        let command = person_command(WorkerRef::Family { index: 0 }, "family_growth_then_minor");
        let before = game.clone();
        assert_eq!(
            game.golem_placement_is_legal(
                0,
                WorkerRef::Family { index: 0 },
                "family_growth_then_minor"
            ),
            legal
        );
        assert_eq!(game, before, "quoting cannot mutate a fixture");
        if legal {
            let start = game.state.trace.len();
            apply(&mut game, command);
            until(&mut game, settled);
            assert_eq!(game.state.players[0].workers.len(), family + 2);
            assert_eq!(births(&game, start).len(), 2);
            assert_eq!(ordinary_uses(&game, start).len(), 2);
        } else {
            reject(&mut game, command);
        }
    }
}

#[test]
fn cz_golem_venus_first_or_second_ordinary_growth_both_reach_three_births_and_two_minors() {
    for venus_first in [false, true] {
        let mut game = fueled_growth(
            &[CardId::VenusFigure],
            &[CardId::FishingRod, CardId::BreadPaddle],
            &[],
        );
        add_rooms(&mut game, 5);
        let start = game.state.trace.len();
        apply(
            &mut game,
            person_command(WorkerRef::Family { index: 0 }, "family_growth_then_minor"),
        );
        until(&mut game, |game| {
            effect_key(game, CardId::VenusFigure).is_some()
        });
        if venus_first {
            choose_effect(&mut game, CardId::VenusFigure);
        }
        until(&mut game, action_choice);
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::FishingRod,
                cost: CostChoice::Resources,
            },
        );
        until(&mut game, |game| {
            births(game, start).len() >= if venus_first { 3 } else { 2 }
                && (effect_key(game, CardId::VenusFigure).is_some() || action_choice(game))
        });
        if !venus_first {
            choose_effect(&mut game, CardId::VenusFigure);
        }
        until(&mut game, action_choice);
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::BreadPaddle,
                cost: CostChoice::Resources,
            },
        );
        until(&mut game, settled);
        assert_eq!(game.state.players[0].workers.len(), 5);
        let facts = births(&game, start);
        assert_eq!(facts.len(), 3);
        let origins: Vec<_> = facts
            .iter()
            .map(|entry| entry.family.as_ref().unwrap().origin.clone())
            .collect();
        let ordinary = FamilyGrowthOrigin::ActionSpace;
        let venus = FamilyGrowthOrigin::CardEffect {
            source: CardId::VenusFigure,
        };
        assert_eq!(
            origins,
            if venus_first {
                vec![ordinary.clone(), venus, ordinary]
            } else {
                vec![ordinary.clone(), ordinary, venus]
            }
        );
        let uses = ordinary_uses(&game, start);
        assert_eq!(uses.len(), 2);
        assert_eq!(uses[0].work_turn, uses[1].work_turn);
        assert_ne!(uses[0].action_cause, uses[1].action_cause);
        assert_eq!(
            facts[if venus_first { 1 } else { 2 }].action_cause,
            facts[if venus_first { 0 } else { 1 }].action_cause
        );
        let cards: Vec<_> = game.state.trace[start..]
            .iter()
            .filter(|entry| entry.stage == Stage::CardBody)
            .map(|entry| entry.card.as_ref().unwrap().card)
            .collect();
        assert_eq!(cards, vec![CardId::FishingRod, CardId::BreadPaddle]);
        assert_eq!(
            game.state.trace[start..]
                .iter()
                .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
                .count(),
            1
        );
    }
}

#[test]
fn cz_golem_venus_played_in_first_minor_only_reacts_to_the_second_ordinary_birth() {
    let mut game = fueled_growth(&[], &[CardId::VenusFigure], &[]);
    add_rooms(&mut game, 5);
    let start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "family_growth_then_minor"),
    );
    until(&mut game, action_choice);
    assert_eq!(births(&game, start).len(), 1);
    assert!(effect_key(&game, CardId::VenusFigure).is_none());
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::VenusFigure,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| {
        effect_key(game, CardId::VenusFigure).is_some()
    });
    assert_eq!(births(&game, start).len(), 2);
    choose_effect(&mut game, CardId::VenusFigure);
    until(&mut game, settled);
    let facts = births(&game, start);
    assert_eq!(facts.len(), 3);
    assert_eq!(
        facts[0].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::ActionSpace
    );
    assert_eq!(
        facts[1].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::ActionSpace
    );
    assert_eq!(
        facts[2].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::VenusFigure
        }
    );
    assert_ne!(facts[0].action_cause, facts[1].action_cause);
    assert_eq!(facts[1].action_cause, facts[2].action_cause);
    assert_eq!(ordinary_uses(&game, start).len(), 2);
}

#[test]
fn cz_golem_optional_venus_cannot_spend_the_disc_reserved_for_compulsory_second_growth() {
    let mut game = fueled_growth(&[CardId::VenusFigure], &[], &[]);
    add_rooms(&mut game, 5);
    game.state.players[0].workers.push(None);
    let start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "family_growth_then_minor"),
    );
    until(&mut game, |game| {
        effect_key(game, CardId::VenusFigure).is_some() || action_choice(game)
    });
    if let Some((player, key)) = effect_key(&game, CardId::VenusFigure) {
        let command = Command::ChooseEffect { player, key };
        assert!(!game.legal_actions().contains(&command));
        reject(&mut game, command);
    }
    until(&mut game, settled);
    assert_eq!(game.state.players[0].workers.len(), 5);
    assert_eq!(births(&game, start).len(), 2);
    assert!(
        births(&game, start)
            .iter()
            .all(|entry| entry.family.as_ref().unwrap().origin == FamilyGrowthOrigin::ActionSpace)
    );
}

#[test]
fn cz_golem_twins_before_first_growth_preserve_second_room_and_disc_or_are_rejected() {
    for (rooms, family, allowed) in [(4, 2, false), (5, 2, true), (5, 3, false)] {
        let mut game = fueled_growth(&[CardId::MotherOfTwins], &[], &[]);
        add_rooms(&mut game, rooms);
        game.state.players[0].workers.resize(family, None);
        let start = game.state.trace.len();
        apply(
            &mut game,
            person_command(WorkerRef::Family { index: 0 }, "family_growth_then_minor"),
        );
        until(&mut game, |game| {
            effect_key(game, CardId::MotherOfTwins).is_some()
        });
        let (player, key) = effect_key(&game, CardId::MotherOfTwins).unwrap();
        let command = Command::ChooseEffect { player, key };
        assert_eq!(game.legal_actions().contains(&command), allowed);
        if allowed {
            apply(&mut game, command);
        } else {
            reject(&mut game, command);
        }
        until(&mut game, settled);
        let facts = births(&game, start);
        assert_eq!(facts.len(), 2);
        assert_eq!(
            facts[0].family.as_ref().unwrap().newborn_workers.len(),
            if allowed { 2 } else { 1 }
        );
        assert_eq!(facts[1].family.as_ref().unwrap().newborn_workers.len(), 1);
        assert_eq!(
            game.state.players[0].workers.len(),
            family + if allowed { 3 } else { 2 }
        );
    }
}

#[test]
fn cz_golem_clapper_counts_each_real_action_use_church_warden_counts_one_person() {
    let mut game = fueled_growth(
        &[CardId::VenusFigure, CardId::Clapper, CardId::ChurchWarden],
        &[],
        &[],
    );
    add_rooms(&mut game, 5);
    let cell = game.state.players[0].farm.legal_field_cells()[0];
    let (farm, _) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap();
    let (farm, cost) = farm
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap();
    game.state.players[0].inventory.insert(Good::Grain, 1);
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
    game.state.players[0].farm = farm;
    let start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "family_growth_then_minor"),
    );
    until(&mut game, |game| {
        effect_key(game, CardId::VenusFigure).is_some()
    });
    choose_effect(&mut game, CardId::VenusFigure);
    until(&mut game, settled);
    assert_eq!(births(&game, start).len(), 3);
    assert_eq!(ordinary_uses(&game, start).len(), 2);
    assert_eq!(game.state.players[0].farm.field_stacks(cell)[0].count, 5);
    assert_eq!(game.worked_people_at_end(0), 1);
    game.capture_work_phase_end();
    assert_eq!(game.state.work_phase_facts.players[0].worked_people, 1);
}

fn play_fixture_minor(game: &mut Game, card: CardId) {
    let round = game.state.round;
    until(game, |game| ready(game, round, 0));
    expose(game, "major_or_minor");
    apply(
        game,
        person_command(WorkerRef::Family { index: 1 }, "major_or_minor"),
    );
    until(game, action_choice);
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
    until(game, settled);
}

#[test]
fn cz_golem_bible_discounts_the_actual_family_reed_hut_or_resident_once_and_never_an_ordinary_guest()
 {
    for card in [
        None,
        Some(CardId::ReedHut),
        Some(CardId::GuestWorker),
        Some(CardId::Guest),
    ] {
        let extra: Vec<_> = card.into_iter().collect();
        let mut game = fixture(
            3,
            &[CardId::Woodcutter, CardId::Bible],
            &extra,
            &[],
            CostChoice::Resources,
        );
        if let Some(card) = card {
            if card == CardId::GuestWorker {
                add_rooms(&mut game, 3);
            }
            play_fixture_minor(&mut game, card);
        }
        until(&mut game, |game| ready(game, 4, 0));
        let worker = match card {
            None => WorkerRef::Family { index: 0 },
            Some(CardId::ReedHut) => WorkerRef::ReedHut,
            Some(_) => WorkerRef::Guest { index: 0 },
        };
        let reed_hut = card == Some(CardId::ReedHut);
        if reed_hut {
            assert_eq!(
                game.person_availability(0, worker).unwrap(),
                worker_availability::WorkerAvailability::WaitingForEarlierPeople
            );
            let first_start = game.state.trace.len();
            apply(
                &mut game,
                person_command(WorkerRef::Family { index: 0 }, "day_laborer"),
            );
            until(&mut game, settled);
            assert_eq!(ordinary_uses(&game, first_start).len(), 2);
            until(&mut game, |game| ready(game, 4, 0));
            apply(
                &mut game,
                person_command(WorkerRef::Family { index: 1 }, "p5_clay_3"),
            );
            until(&mut game, settled);
            until(&mut game, |game| ready(game, 4, 0));
            assert!(game.person_availability(0, worker).unwrap().is_available());
        }
        let person = game.worker_identity(0, worker).unwrap();
        let start = game.state.trace.len();
        let food = game.state.players[0].inventory[&Good::Food];
        apply(
            &mut game,
            person_command(
                worker,
                if reed_hut {
                    "plow_field"
                } else {
                    "day_laborer"
                },
            ),
        );
        until(&mut game, settled);
        assert_eq!(
            ordinary_uses(&game, start).len(),
            if reed_hut { 1 } else { 2 }
        );
        assert_eq!(game.worker_identity(0, worker), Some(person));
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            food + if reed_hut { 0 } else { 4 }
        );
        let needs = game.individual_feeding_requirements(0);
        if card == Some(CardId::Guest) {
            assert!(!needs.iter().any(|need| need.worker == worker));
            assert!(needs.iter().all(|need| need.food == 2));
        } else {
            assert_eq!(
                needs
                    .iter()
                    .find(|need| need.worker == worker)
                    .unwrap()
                    .food,
                1
            );
            assert!(
                needs
                    .iter()
                    .filter(|need| need.worker != worker)
                    .all(|need| need.food
                        == if reed_hut && need.worker == (WorkerRef::Family { index: 0 }) {
                            1
                        } else {
                            2
                        })
            );
        }
        until(&mut game, |game| {
            game.feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
        });
        let required: u32 = game
            .individual_feeding_requirements(0)
            .iter()
            .map(|need| need.food)
            .sum();
        assert_eq!(game.feeding_observation().unwrap().required, required);
        if card != Some(CardId::Guest) {
            assert_eq!(
                game.individual_feeding_requirements(0)
                    .iter()
                    .find(|need| need.worker == worker)
                    .unwrap()
                    .food,
                1
            );
        }
        let food = game.state.players[0].inventory[&Good::Food];
        apply(
            &mut game,
            Command::Feed {
                player: 0,
                food: required,
            },
        );
        until(&mut game, |game| {
            game.feeding_observation()
                .is_some_and(|feeding| feeding.player == 1)
        });
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            food - required
        );
    }
}

#[test]
fn cz_golem_first_on_card_placement_consumes_first_person_and_other_player_cannot_borrow_fuel() {
    let mut game = fueled_with(&[CardId::FamilySingers], &[], &[]);
    let start = game.state.trace.len();
    apply(
        &mut game,
        Command::PlacePersonOnCard {
            player: 0,
            worker: WorkerRef::Family { index: 0 },
            card: CardId::FamilySingers,
        },
    );
    until(&mut game, settled);
    assert_eq!(ordinary_uses(&game, start).len(), 0);
    let card_placements = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|entry| {
            entry.round == 2
                && entry.boundary.is_none()
                && matches!(
                    entry.result,
                    Some(LifecycleResult::CardWorkerPlacement { .. })
                )
        })
        .count();
    assert_eq!(card_placements, 1);
    assert!(ready(&game, 2, 1));
    let foreign_start = game.state.trace.len();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "forest".into(),
        },
    );
    until(&mut game, settled);
    assert_eq!(ordinary_uses(&game, foreign_start).len(), 1);
    until(&mut game, |game| ready(game, 2, 0));
    let second_start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 1 }, "p5_reed_stone_wood"),
    );
    until(&mut game, settled);
    assert_eq!(ordinary_uses(&game, second_start).len(), 1);
}

#[test]
fn cz_golem_foreign_card_space_charges_two_actual_fees_and_preserves_owner_and_recipient() {
    let mut game = fueled_with(
        &[],
        &[],
        &[
            CardId::Woodcutter,
            CardId::WellBuilder,
            CardId::ClayPlasterer,
            CardId::ClayDeposit,
        ],
    );
    let start = game.state.trace.len();
    let food = game.state.players[0].inventory[&Good::Food];
    let owner_food = game.state.players[1].inventory[&Good::Food];
    let clay = game.state.players[0].inventory[&Good::Clay];
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "clay_deposit"),
    );
    for fee_index in 0..2 {
        until(&mut game, |game| {
            game.state.lifecycle.front().is_some_and(|step| {
                step.event.boundary.is_none()
                    && matches!(step.effect, LifecycleEffect::TransferActionSpaceFee { .. })
            })
        });
        let key = format!("golem-actual-foreign-fee-{fee_index}");
        let response = game.apply(&key, Command::Advance).unwrap();
        let once = game.clone();
        assert_eq!(game.apply(&key, Command::Advance).unwrap(), response);
        assert_eq!(game, once, "an accepted fee Body can only transfer once");
    }
    until(&mut game, settled);
    assert_eq!(ordinary_uses(&game, start).len(), 2);
    assert_eq!(game.state.players[0].inventory[&Good::Clay], clay + 10);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 2);
    assert_eq!(game.state.players[1].inventory[&Good::Food], owner_food + 2);
    let fees: Vec<_> = game.state.lifecycle_trace.iter().filter(|entry| entry.round == 2 && entry.boundary.is_none() && matches!(&entry.subject, Some(LifecycleSubject::ActionSpaceFee { fee }) if fee.source.card == CardId::ClayDeposit)).collect();
    assert_eq!(fees.len(), 2);
    assert_ne!(fees[0].operation.event_id, fees[1].operation.event_id);
    let use_ids: Vec<_> = ordinary_uses(&game, start)
        .iter()
        .map(|entry| entry.operation.as_ref().unwrap().event_id)
        .collect();
    assert_ne!(use_ids[0], use_ids[1]);
    assert_eq!(
        fees.iter()
            .map(|fee| fee.operation.parent_event_id)
            .collect::<Vec<_>>(),
        use_ids.into_iter().map(Some).collect::<Vec<_>>()
    );
    for fee in fees {
        assert_eq!(fee.actor, Some(0));
        assert!(
            matches!(&fee.subject, Some(LifecycleSubject::ActionSpaceFee { fee }) if fee.source.owner == 1 && fee.goods == goods(&[(Good::Food, 1)]))
        );
        assert!(
            matches!(&fee.result, Some(LifecycleResult::PlayerTransfer { recipient: 1, goods: amount }) if *amount == goods(&[(Good::Food, 1)]))
        );
    }
    let visits: Vec<_> = ordinary_uses(&game, start)
        .iter()
        .map(|entry| {
            entry
                .action_use
                .as_ref()
                .unwrap()
                .card_space_visit
                .as_ref()
                .unwrap()
                .source
        })
        .collect();
    assert!(
        visits
            .iter()
            .all(|source| source.owner == 1 && source.card == CardId::ClayDeposit)
    );
}

#[test]
fn cz_golem_occupied_space_spends_one_bureaucrat_permission_but_two_real_action_fees() {
    let mut game = fixture(
        1,
        &[],
        &[CardId::Bureaucrat],
        &[CardId::Sycophant],
        CostChoice::Resources,
    );
    until(&mut game, |game| ready(game, 1, 0));
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 1 }, "occupation"),
    );
    until(&mut game, action_choice);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Bureaucrat,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| {
        game.stored_good_deposit_choices().is_some()
    });
    let source = game.stored_good_source(0, CardId::Bureaucrat).unwrap();
    apply(
        &mut game,
        Command::UseStoredGood {
            player: 0,
            source,
            action: StoredGoodAction::Deposit { amount: 3 },
        },
    );
    until(&mut game, |game| ready(game, 2, 0));
    // Occupancy is injected to isolate permission consumption from turn order.
    game.state.players[1].workers[0] = Some("grain_seeds".into());
    let food = game.state.players[0].inventory[&Good::Food];
    let owner_food = game.state.players[1].inventory[&Good::Food];
    let start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "grain_seeds"),
    );
    until(&mut game, settled);
    assert_eq!(game.stored_good_remaining(source, Good::Food), 2);
    assert_eq!(ordinary_uses(&game, start).len(), 2);
    assert_eq!(game.space_occupants("grain_seeds").len(), 2);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 2);
    assert_eq!(game.state.players[1].inventory[&Good::Food], owner_food + 4);
    let payments = game.state.lifecycle_trace.iter().filter(|entry| entry.round == 2 && entry.boundary.is_none() && matches!(entry.result, Some(LifecycleResult::StoredGoodChange { source: actual, change: StoredGoodChange::PlacementPayment { .. }, .. }) if actual == source)).count();
    assert_eq!(payments, 1);
}

#[test]
fn cz_golem_clapper_played_first_minor_counts_first_use_once_and_second_use_once() {
    let mut game = fueled_growth(&[], &[CardId::Clapper], &[]);
    add_rooms(&mut game, 4);
    let cell = game.state.players[0].farm.legal_field_cells()[0];
    let (farm, _) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap();
    let (farm, cost) = farm
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap();
    game.state.players[0].inventory.insert(Good::Grain, 1);
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
    game.state.players[0].farm = farm;
    let start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "family_growth_then_minor"),
    );
    until(&mut game, action_choice);
    assert_eq!(game.state.players[0].farm.field_stacks(cell)[0].count, 3);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Clapper,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, refill_body);
    assert_eq!(game.state.players[0].farm.field_stacks(cell)[0].count, 4);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].farm.field_stacks(cell)[0].count, 5);
    assert_eq!(births(&game, start).len(), 2);
    assert_eq!(ordinary_uses(&game, start).len(), 2);
}

#[test]
fn cz_golem_legal_madonna_return_before_fuel_cancels_fuel_and_after_fuel_preserves_earned_pair() {
    for earned in [false, true] {
        let mut game = fixture(
            1,
            &[CardId::FishingRod],
            &[CardId::MadonnaStatue],
            &[],
            CostChoice::Resources,
        );
        let source = game.stored_good_source(0, CardId::Golem).unwrap();
        if earned {
            until(&mut game, |game| ready(game, 2, 0));
        } else {
            until(&mut game, |game| ready(game, 1, 0));
        }
        let round = game.state.round;
        let start = game.state.trace.len();
        let worker = if earned { 0 } else { 1 };
        let space = if earned {
            "starting_player"
        } else {
            "major_or_minor"
        };
        expose(&mut game, space);
        apply(
            &mut game,
            person_command(WorkerRef::Family { index: worker }, space),
        );
        until(&mut game, action_choice);
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::MadonnaStatue,
                cost: CostChoice::ReturnImprovements {
                    cards: vec![CardId::Golem, CardId::FishingRod],
                },
            },
        );
        until(&mut game, settled);
        assert!(
            !game
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Golem)
        );
        assert_eq!(
            ordinary_uses(&game, start).len(),
            if earned { 2 } else { 1 }
        );
        assert_eq!(
            game.stored_good_remaining(source, Good::Clay),
            if earned { 1 } else { 2 }
        );
        until(&mut game, |game| ready(game, round + 1, 0));
        let next_start = game.state.trace.len();
        apply(
            &mut game,
            person_command(WorkerRef::Family { index: 0 }, "forest"),
        );
        until(&mut game, settled);
        assert_eq!(ordinary_uses(&game, next_start).len(), 1);
        assert!(!game.state.lifecycle_trace.iter().any(|entry| entry.round == round + 1 && entry.boundary.is_none() && matches!(entry.result, Some(LifecycleResult::StoredGoodChange { source: actual, change: StoredGoodChange::RoundFuel { .. }, .. }) if actual == source)));
    }
}

#[test]
fn cz_golem_foreign_midwife_receipts_keep_each_birth_cause_and_close_undo() {
    let mut game = fueled_growth(&[CardId::VenusFigure], &[], &[CardId::Midwife]);
    add_rooms(&mut game, 5);
    let food = game.state.players[1].inventory[&Good::Food];
    let start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "family_growth_then_minor"),
    );
    until(&mut game, |game| {
        effect_key(game, CardId::VenusFigure).is_some()
    });
    choose_effect(&mut game, CardId::VenusFigure);
    until(&mut game, settled);
    let facts = births(&game, start);
    assert_eq!(facts.len(), 3);
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|entry| {
            if entry.round == 5
                && entry.boundary.is_none()
                && let Some(LifecycleResult::AbilityReceipt { source, goods, .. }) = &entry.result
                && source.card() == CardId::Midwife
            {
                return Some((
                    entry.actor,
                    source.trigger_event_id,
                    entry.action_cause,
                    goods.clone(),
                ));
            }
            None
        })
        .collect();
    assert_eq!(receipts.len(), 3);
    assert_eq!(game.state.players[1].inventory[&Good::Food], food + 5);
    for (actor, trigger, cause, _) in receipts {
        assert_eq!(actor, Some(1));
        assert_eq!(cause.unwrap().player, 0);
        assert!(facts.iter().any(
            |birth| birth.operation.as_ref().unwrap().event_id == trigger
                && birth.action_cause == cause
        ));
    }
    reject(&mut game, Command::Undo { player: 0 });
}

#[test]
fn cz_golem_bagpiper_played_second_returns_the_same_person_and_finishes_without_a_third_use() {
    let mut game = fueled_with(&[], &[CardId::Woodcutter, CardId::Bagpiper], &[]);
    let worker = WorkerRef::Family { index: 0 };
    let person = game.worker_identity(0, worker).unwrap();
    let start = game.state.trace.len();
    apply(&mut game, person_command(worker, "occupation"));
    until(&mut game, action_choice);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Woodcutter,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| {
        action_choice(game)
            && game
                .state
                .pending
                .as_ref()
                .unwrap()
                .golem_repeat
                .is_some_and(|repeat| repeat.stage == golem::RepeatStage::Second)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Bagpiper,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, settled);
    assert_eq!(game.worker_identity(0, worker), Some(person));
    assert_eq!(game.state.players[0].workers[0], None);
    assert!(matches!(
        game.person_availability(0, worker).unwrap(),
        worker_availability::WorkerAvailability::Available
    ));
    assert_eq!(ordinary_uses(&game, start).len(), 2);
    assert_eq!(
        game.state.trace[start..]
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
            .count(),
        1
    );
    let cards: Vec<_> = game.state.trace[start..]
        .iter()
        .filter(|entry| entry.stage == Stage::CardBody)
        .map(|entry| entry.card.as_ref().unwrap().card)
        .collect();
    assert_eq!(cards, vec![CardId::Woodcutter, CardId::Bagpiper]);
    assert_eq!(game.state.current_player, Some(1));
}

#[test]
fn cz_golem_finishing_first_optional_timing_must_preserve_the_second_foreign_fee() {
    let mut game = fueled_with(&[CardId::FieldWatchman], &[], &[CardId::Sycophant]);
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    let start = game.state.trace.len();
    let owner_food = game.state.players[1].inventory[&Good::Food];
    let command = person_command(WorkerRef::Family { index: 0 }, "grain_seeds");
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    until(&mut game, |game| {
        effect_key(game, CardId::FieldWatchman).is_some()
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    assert!(game.action_receipt_facts().unwrap().advance.is_none());
    let finish = Command::FinishTiming { player: 0 };
    assert!(
        !game.legal_actions().contains(&finish),
        "closing the last owner conversion window must not strand a compulsory fee"
    );
    reject(&mut game, finish.clone());
    apply(
        &mut game,
        Command::ConvertRaw {
            player: 0,
            good: Good::Grain,
            amount: 1,
        },
    );
    until(&mut game, |game| {
        effect_key(game, CardId::FieldWatchman).is_some()
    });
    assert!(game.legal_actions().contains(&finish));
    apply(&mut game, finish);
    until(&mut game, settled);
    assert_eq!(ordinary_uses(&game, start).len(), 2);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
    assert_eq!(game.state.players[1].inventory[&Good::Food], owner_food + 4);
    assert!(
        game.state.players[0].farm.fields().is_empty(),
        "Field Watchman's optional plow was declined on both uses"
    );
}

#[test]
fn cz_golem_robber_skip_does_not_consume_first_person_entitlement() {
    let mut game = fueled_with(&[CardId::Robber], &[], &[]);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::Robber)
        .unwrap();
    let start = game.state.trace.len();
    apply(
        &mut game,
        Command::SkipWorkTurn {
            player: 0,
            source,
            good: Good::Food,
        },
    );
    until(&mut game, settled);
    assert!(game.state.players[0].workers.iter().all(Option::is_none));
    assert_eq!(game.state.trace.len(), start);
    until(&mut game, |game| ready(game, 2, 0));
    let start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "forest"),
    );
    until(&mut game, settled);
    assert_eq!(ordinary_uses(&game, start).len(), 2);
}

#[test]
fn cz_golem_lasso_pair_waits_for_both_first_person_uses_then_places_the_second_person_once() {
    let mut game = fixture(1, &[CardId::Lasso], &[], &[], CostChoice::Resources);
    expose(&mut game, "sheep");
    until(&mut game, |game| ready(game, 2, 0));
    let start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "sheep"),
    );
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game.state.pending.as_ref().is_some_and(|pending| {
                pending.stage == Stage::Handoff
                    && pending
                        .golem_repeat
                        .is_some_and(|repeat| repeat.stage == golem::RepeatStage::Second)
            })
    });
    assert_eq!(ordinary_uses(&game, start).len(), 2);
    let second = person_command(WorkerRef::Family { index: 1 }, "clay_pit");
    assert!(game.person_pair_placement_actions().contains(&second));
    apply(&mut game, second);
    until(&mut game, settled);
    assert_eq!(ordinary_uses(&game, start).len(), 3);
    assert_eq!(
        game.state.trace[start..]
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
            .count(),
        2
    );
    assert_eq!(
        game.state.players[0].workers,
        vec![Some("sheep".into()), Some("clay_pit".into())]
    );
    assert_eq!(game.state.current_player, Some(1));
}

fn unsupported_governor_occupations() -> Vec<CardId> {
    let unsupported: Vec<_> = cards::all_metadata()
        .iter()
        .filter(|metadata| {
            metadata.kind == cards::CardKind::Occupation && cards::card(metadata.id).is_err()
        })
        .take(4)
        .map(|metadata| metadata.id)
        .collect();
    assert_eq!(unsupported.len(), 4);
    unsupported
}

// The pile and opening stock are local fixtures. Golem's card body and the
// following round's fuel body still establish the entitlement through commands.
fn governor_repeat_fixture(pile: Vec<CardId>, known_woodcutter: bool) -> Game {
    let mut hand = vec![CardId::Governor];
    if known_woodcutter {
        hand.push(CardId::Woodcutter);
    }
    let mut game = fixture_with_occupation_pile(1, &[], &hand, &[], CostChoice::Resources, pile);
    until(&mut game, |game| ready(game, 2, 0));
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .iter()
            .all(|&card| cards::metadata(card).kind != cards::CardKind::Occupation)
    );
    assert_eq!(
        game.golem_paid_clay(game.stored_good_source(0, CardId::Golem).unwrap()),
        2
    );
    game
}

#[test]
fn cz_golem_governor_unrevealed_occupation_order_cannot_decide_placement_legality() {
    let unsupported = unsupported_governor_occupations();
    let first = std::iter::once(CardId::Woodcutter)
        .chain(unsupported.iter().copied())
        .collect();
    let last = unsupported
        .into_iter()
        .chain(std::iter::once(CardId::Woodcutter))
        .collect();
    let mut visible_top = governor_repeat_fixture(first, false);
    let mut hidden_fifth = governor_repeat_fixture(last, false);
    assert_eq!(
        visible_top.card_observation(0),
        hidden_fifth.card_observation(0)
    );
    assert_eq!(visible_top.state.players, hidden_fifth.state.players);
    assert_eq!(visible_top.state.spaces, hidden_fifth.state.spaces);
    assert_eq!(visible_top.state.trace, hidden_fifth.state.trace);
    assert_eq!(
        visible_top.state.lifecycle_trace,
        hidden_fifth.state.lifecycle_trace
    );
    assert_eq!(visible_top.state.card_table.occupation_pile().len(), 5);
    assert_eq!(
        visible_top
            .state
            .card_table
            .occupation_pile()
            .iter()
            .copied()
            .collect::<BTreeSet<_>>(),
        hidden_fifth
            .state
            .card_table
            .occupation_pile()
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
    );
    assert!(visible_top.governor_observation(0).is_none());
    assert!(hidden_fifth.governor_observation(0).is_none());
    let worker = WorkerRef::Family { index: 0 };
    let top_legal = visible_top.golem_placement_is_legal(0, worker, "occupation");
    let fifth_legal = hidden_fifth.golem_placement_is_legal(0, worker, "occupation");
    assert_eq!(
        top_legal, fifth_legal,
        "only unrevealed pile order differs; top-four Woodcutter={top_legal}, fifth Woodcutter={fifth_legal}"
    );
    assert!(
        !top_legal,
        "a second occupation must be provable from already known cards"
    );
    let command = person_command(worker, "occupation");
    reject(&mut visible_top, command.clone());
    reject(&mut hidden_fifth, command);
}

#[test]
fn cz_golem_governor_known_second_occupation_remains_legal_when_optional_free_play_is_declined() {
    let mut pile = unsupported_governor_occupations();
    pile[0] = CardId::Cook;
    pile[1] = CardId::WellBuilder;
    let mut game = governor_repeat_fixture(pile, true);
    let worker = WorkerRef::Family { index: 0 };
    assert!(game.golem_placement_is_legal(0, worker, "occupation"));
    let start = game.state.trace.len();
    apply(&mut game, person_command(worker, "occupation"));
    until(&mut game, action_choice);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Governor,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| game.governor_keep_choices().is_some());
    assert_eq!(game.governor_observation(0).unwrap().count, 4);
    apply(
        &mut game,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Keep {
                positions: vec![0, 1],
            },
        },
    );
    until(&mut game, |game| {
        action_choice(game) && game.governor_grant().is_some()
    });
    apply(&mut game, Command::FinishAction { player: 0 });
    until(&mut game, |game| {
        action_choice(game)
            && game.governor_grant().is_none()
            && game
                .state
                .pending
                .as_ref()
                .unwrap()
                .golem_repeat
                .is_some_and(|repeat| repeat.stage == golem::RepeatStage::Second)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Woodcutter,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, settled);
    assert_eq!(ordinary_uses(&game, start).len(), 2);
    let plays: Vec<_> = game.state.trace[start..]
        .iter()
        .filter(|entry| entry.stage == Stage::CardBody)
        .map(|entry| entry.card.as_ref().unwrap())
        .collect();
    assert_eq!(plays.len(), 2);
    assert_eq!(plays[0].card, CardId::Governor);
    assert!(plays[0].payment.is_empty());
    assert_eq!(plays[1].card, CardId::Woodcutter);
    assert_eq!(plays[1].payment, goods(&[(Good::Food, 1)]));
}

#[test]
fn cz_golem_resource_rich_first_placement_observation_keeps_fences_and_finishes_promptly() {
    let mut game = fueled();
    expose(&mut game, "fences");
    game.state.players[0].inventory.insert(Good::Wood, 15);
    let before = game.clone();
    let started = std::time::Instant::now();
    let observation = game.observe(0).unwrap();
    let elapsed = started.elapsed();
    assert!(observation.legal_actions.iter().any(|command| matches!(command, Command::Place { player: 0, worker: 0, space } if space == "fences")));
    assert_eq!(
        game, before,
        "observing cannot mutate state, allocators, ledger or undo"
    );
    assert!(
        elapsed < std::time::Duration::from_secs(30),
        "resource-rich Golem placement observation took {elapsed:?}"
    );
}

#[test]
fn cz_golem_governor_actually_revealed_kept_occupation_can_replace_the_known_second_choice() {
    let mut pile = unsupported_governor_occupations();
    pile[0] = CardId::Cook;
    let mut game = governor_repeat_fixture(pile, true);
    assert!(
        !game
            .state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Cook)
    );
    let start = game.state.trace.len();
    apply(
        &mut game,
        person_command(WorkerRef::Family { index: 0 }, "occupation"),
    );
    until(&mut game, action_choice);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Governor,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| game.governor_keep_choices().is_some());
    assert_eq!(
        game.governor_observation(0)
            .unwrap()
            .cards
            .as_ref()
            .unwrap()[0],
        CardId::Cook
    );
    apply(
        &mut game,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Keep {
                positions: vec![0, 1],
            },
        },
    );
    until(&mut game, |game| {
        action_choice(game) && game.governor_grant().is_some()
    });
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Cook)
    );
    apply(&mut game, Command::FinishAction { player: 0 });
    until(&mut game, |game| {
        action_choice(game)
            && game.governor_grant().is_none()
            && game
                .state
                .pending
                .as_ref()
                .unwrap()
                .golem_repeat
                .is_some_and(|repeat| repeat.stage == golem::RepeatStage::Second)
    });
    let newly_known = Command::ChooseCard {
        player: 0,
        card: CardId::Cook,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&newly_known));
    apply(&mut game, newly_known);
    until(&mut game, settled);
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Cook)
    );
    let plays: Vec<_> = game.state.trace[start..]
        .iter()
        .filter(|entry| entry.stage == Stage::CardBody)
        .map(|entry| entry.card.as_ref().unwrap())
        .collect();
    assert_eq!(plays.len(), 2);
    assert_eq!(plays[0].card, CardId::Governor);
    assert_eq!(plays[1].card, CardId::Cook);
    assert_eq!(plays[1].payment, goods(&[(Good::Food, 1)]));
    assert_eq!(ordinary_uses(&game, start).len(), 2);
}

#[test]
fn cz_golem_broom_unknown_replacements_cannot_replace_the_known_second_minor_before_draw() {
    let mut base = fueled_with(&[], &[CardId::Broom, CardId::FishingRod], &[]);
    expose(&mut base, "major_or_minor");
    base.state.players[0].inventory = goods(&[(Good::Wood, 2)]);
    let mut left = base.clone();
    let mut right = base;
    left.state.card_random = card_random::CardRandomStream::new(0);
    right.state.card_random = card_random::CardRandomStream::new(1);
    let pool = left.state.card_table.undealt_minors(&left.decks);
    let mut left_probe = left.state.card_random;
    let mut right_probe = right.state.card_random;
    assert_ne!(
        left_probe.draw_indices(pool.len() as u32, 7).unwrap(),
        right_probe.draw_indices(pool.len() as u32, 7).unwrap()
    );
    assert_eq!(left.card_observation(0), right.card_observation(0));
    assert_eq!(left.state.players, right.state.players);
    for game in [&mut left, &mut right] {
        let start = game.state.trace.len();
        let hand = game.state.card_table.hand(0).unwrap().clone();
        let stream = game.state.card_random;
        apply(
            game,
            person_command(WorkerRef::Family { index: 0 }, "major_or_minor"),
        );
        until(game, action_choice);
        let unknown_first = Command::ChooseCard {
            player: 0,
            card: CardId::Broom,
            cost: CostChoice::Resources,
        };
        assert!(!game.legal_actions().contains(&unknown_first));
        reject(game, unknown_first);
        assert_eq!(game.state.card_table.hand(0).unwrap(), &hand);
        assert_eq!(game.state.card_random, stream);
        assert_eq!(game.state.card_table.undealt_minors(&game.decks), pool);
        apply(
            game,
            Command::ChooseCard {
                player: 0,
                card: CardId::FishingRod,
                cost: CostChoice::Resources,
            },
        );
        until(game, |game| {
            action_choice(game)
                && game
                    .state
                    .pending
                    .as_ref()
                    .unwrap()
                    .golem_repeat
                    .is_some_and(|repeat| repeat.stage == golem::RepeatStage::Second)
        });
        apply(
            game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Broom,
                cost: CostChoice::Resources,
            },
        );
        until(game, settled);
        assert_eq!(ordinary_uses(game, start).len(), 2);
        assert_ne!(
            game.state.card_random, stream,
            "the second real Broom play still performs its private draw"
        );
        let redraws: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter_map(|entry| match &entry.result {
                Some(LifecycleResult::MinorHandRedraw { drawn, .. })
                    if entry.round == 2 && entry.boundary.is_none() =>
                {
                    Some(drawn)
                }
                _ => None,
            })
            .collect();
        assert_eq!(redraws.len(), 1);
        assert_eq!(redraws[0].len(), 7);
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::FishingRod)
        );
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Broom)
        );
    }
}

fn private_streams_with_both_first_indices() -> [card_random::CardRandomStream; 2] {
    std::array::from_fn(|wanted| {
        (0..64)
            .find_map(|seed| {
                let stream = card_random::CardRandomStream::new(seed);
                let mut probe = stream;
                (probe.draw_indices(2, 1).unwrap()[0] == wanted as u32).then_some(stream)
            })
            .expect("bounded two-card random stream witnesses")
    })
}

#[test]
fn cz_golem_student_random_choice_requires_every_known_hand_outcome_to_preserve_the_second_use() {
    let streams = private_streams_with_both_first_indices();
    for unsafe_return in [false, true] {
        let second_card = if unsafe_return {
            CardId::Bagpiper
        } else {
            CardId::Cook
        };
        let mut base = fueled_with(
            &[CardId::PerpetualStudent],
            &[CardId::Woodcutter, second_card],
            &[],
        );
        base.state.players[0].inventory = goods(&[(Good::Food, 2)]);
        let mut left = base.clone();
        let mut right = base;
        left.state.card_random = streams[0];
        right.state.card_random = streams[1];
        assert_eq!(left.card_observation(0), right.card_observation(0));
        assert_eq!(left.state.players, right.state.players);
        let mut actual_first = Vec::new();
        for game in [&mut left, &mut right] {
            let start = game.state.trace.len();
            apply(
                game,
                person_command(WorkerRef::Family { index: 0 }, "occupation"),
            );
            until(game, action_choice);
            let random = Command::ChooseRandomOccupation {
                player: 0,
                cost: CostChoice::Resources,
            };
            assert_eq!(game.legal_actions().contains(&random), !unsafe_return);
            if unsafe_return {
                reject(game, random);
                let ordinary = Command::ChooseCard {
                    player: 0,
                    card: CardId::Woodcutter,
                    cost: CostChoice::Resources,
                };
                assert!(game.legal_actions().contains(&ordinary));
                apply(game, ordinary);
            } else {
                apply(game, random);
            }
            until(game, |game| {
                action_choice(game)
                    && game
                        .state
                        .pending
                        .as_ref()
                        .unwrap()
                        .golem_repeat
                        .is_some_and(|repeat| repeat.stage == golem::RepeatStage::Second)
            });
            let remaining = game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .iter()
                .copied()
                .find(|&card| cards::metadata(card).kind == cards::CardKind::Occupation)
                .unwrap();
            apply(
                game,
                Command::ChooseCard {
                    player: 0,
                    card: remaining,
                    cost: CostChoice::Resources,
                },
            );
            until(game, settled);
            let plays: Vec<_> = game.state.trace[start..]
                .iter()
                .filter(|entry| entry.stage == Stage::CardBody)
                .map(|entry| entry.card.as_ref().unwrap().card)
                .collect();
            assert_eq!(plays.len(), 2);
            actual_first.push(plays[0]);
            assert_eq!(ordinary_uses(game, start).len(), 2);
            if unsafe_return {
                assert_eq!(plays, vec![CardId::Woodcutter, CardId::Bagpiper]);
                assert!(game.state.players[0].workers[0].is_none());
            }
        }
        if !unsafe_return {
            assert_ne!(
                actual_first[0], actual_first[1],
                "both physical random outcomes were exercised"
            );
        }
    }
}

#[test]
fn cz_golem_therapist_student_random_replacement_requires_every_known_alternative_to_be_safe() {
    let streams = private_streams_with_both_first_indices();
    for unsafe_return in [false, true] {
        let alternative = if unsafe_return {
            CardId::Bagpiper
        } else {
            CardId::WellBuilder
        };
        let mut base = fueled_with(
            &[CardId::PerpetualStudent],
            &[CardId::Cook, CardId::Woodcutter, alternative],
            &[CardId::Therapist],
        );
        base.state.players[0].inventory = goods(&[(Good::Food, 2)]);
        let start = base.state.trace.len();
        apply(
            &mut base,
            person_command(WorkerRef::Family { index: 0 }, "occupation"),
        );
        until(&mut base, action_choice);
        apply(
            &mut base,
            Command::ChooseCard {
                player: 0,
                card: CardId::Cook,
                cost: CostChoice::Resources,
            },
        );
        until(&mut base, |game| {
            effect_key(game, CardId::Therapist).is_some()
        });
        choose_effect(&mut base, CardId::Therapist);
        until(&mut base, |game| {
            game.occupation_replacement_waiting().is_some()
        });
        assert_eq!(
            base.occupation_replacement_waiting().unwrap().2,
            CardId::Cook
        );
        assert_eq!(base.random_replacement_candidates(0, CardId::Cook).len(), 2);
        let mut left = base.clone();
        let mut right = base;
        left.state.card_random = streams[0];
        right.state.card_random = streams[1];
        assert_eq!(left.card_observation(0), right.card_observation(0));
        assert_eq!(left.state.players, right.state.players);
        let mut actual_first = Vec::new();
        for game in [&mut left, &mut right] {
            let stream = game.state.card_random;
            let random = Command::ChooseRandomOccupation {
                player: 0,
                cost: CostChoice::Resources,
            };
            assert_eq!(game.legal_actions().contains(&random), !unsafe_return);
            if unsafe_return {
                reject(game, random);
                let manual = Command::ChooseCard {
                    player: 0,
                    card: CardId::Woodcutter,
                    cost: CostChoice::Resources,
                };
                assert!(game.legal_actions().contains(&manual));
                apply(game, manual);
            } else {
                apply(game, random);
            }
            until(game, |game| {
                action_choice(game)
                    && game
                        .state
                        .pending
                        .as_ref()
                        .unwrap()
                        .golem_repeat
                        .is_some_and(|repeat| repeat.stage == golem::RepeatStage::Second)
            });
            assert!(
                game.state
                    .card_table
                    .hand(0)
                    .unwrap()
                    .contains(&CardId::Cook)
            );
            apply(
                game,
                Command::ChooseCard {
                    player: 0,
                    card: CardId::Cook,
                    cost: CostChoice::Resources,
                },
            );
            until(game, settled);
            let plays: Vec<_> = game.state.trace[start..]
                .iter()
                .filter(|entry| entry.stage == Stage::CardBody)
                .map(|entry| entry.card.as_ref().unwrap().card)
                .collect();
            assert_eq!(plays.len(), 2);
            assert_eq!(plays[1], CardId::Cook);
            actual_first.push(plays[0]);
            assert_eq!(ordinary_uses(game, start).len(), 2);
            assert!(game.state.lifecycle_trace.iter().any(|entry| entry.round == 2 && entry.boundary.is_none()
                && matches!(entry.result, Some(LifecycleResult::OccupationReplacement { original: CardId::Cook, selected, random, .. }) if selected == plays[0] && random == !unsafe_return)));
            if unsafe_return {
                assert_eq!(plays[0], CardId::Woodcutter);
                assert_eq!(game.state.card_random, stream);
            }
        }
        if !unsafe_return {
            assert_ne!(
                actual_first[0], actual_first[1],
                "both replacement outcomes were exercised"
            );
        }
    }
}
