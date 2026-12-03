use super::*;
use crate::occupation_sources::{
    BorrowedRuleSource, LeaseExpiry, OccupationLease, PhysicalRuleSource, RuleSource,
};
use crate::rounds::LifecycleEffect;

#[track_caller]
fn apply(game: &mut Game, command: Command) {
    let summary = format!("{command:?}");
    if let Err(error) = game.apply(&format!("jack-newer-{}", game.ledger.len()), command) {
        panic!(
            "{summary}: {error}; round {}, stage {:?}, guest {:?}",
            game.state.round,
            game.state.pending.as_ref().map(|pending| pending.stage),
            game.delayed_guest_offer()
        );
    }
}

fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("jack-newer-rejected", command).is_err());
    assert!(
        game == &before,
        "rejected operation changed the complete game"
    );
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

fn stage(game: &Game, expected: Stage) -> bool {
    game.state.lifecycle.is_empty()
        && game.timing_observation().is_none()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == expected)
}

fn amount(game: &Game, player: usize, good: Good) -> u32 {
    game.state.players[player]
        .inventory
        .get(&good)
        .copied()
        .unwrap_or(0)
}

fn effect(game: &Game, player: usize, card: CardId) -> Option<Command> {
    game.during_ability_sources()
        .into_iter()
        .find(|&(owner, source, _)| owner == player && source == card)
        .map(|(_, _, key)| Command::ChooseEffect { player, key })
}

fn timing_key(game: &Game, card: CardId) -> Option<(usize, BoundaryKey)> {
    let timing = game.timing_observation()?;
    timing
        .choices
        .iter()
        .find(|choice| choice.source_card == card)
        .map(|choice| (timing.player, choice.key))
}

fn choose_borrow(game: &mut Game, card: CardId) {
    let (player, key) = timing_key(game, CardId::JackOfAllTrades)
        .or_else(|| {
            game.during_ability_sources()
                .into_iter()
                .find(|&(owner, source, _)| owner == 0 && source == CardId::JackOfAllTrades)
                .map(|(owner, _, key)| (owner, key))
        })
        .expect("a real Jack borrowing decision");
    assert_eq!(player, 0);
    apply(
        game,
        Command::ChooseEffectOption {
            player,
            key,
            option: rule_actions::EffectOption::BorrowOccupation { owner: 1, card },
        },
    );
}

fn borrowed(game: &Game) -> OccupationLease {
    game.state
        .card_table
        .occupation_lease()
        .expect("live copied occupation")
}

fn renew_lease(game: &mut Game, lease: OccupationLease) {
    let replacement = OccupationLease {
        source: BorrowedRuleSource {
            event_id: game.allocate_id().unwrap(),
            ..lease.source
        },
        ..lease
    };
    game.state
        .card_table
        .install_occupation_lease(replacement)
        .unwrap();
}

fn invalidate_hero_lease(game: &mut Game, lease: OccupationLease, fault: u8) {
    match fault {
        0 => {
            game.state.card_table.expire_occupation_lease(lease.expiry);
        }
        1 => renew_lease(game, lease),
        _ => {
            let source = if fault == 2 {
                lease.source.copied
            } else {
                lease.source.jack
            };
            let cause = game.allocate_id().unwrap();
            game.state
                .card_table
                .deactivate_occupation(source.owner, source.card, source.activation_event_id, cause)
                .unwrap();
        }
    }
}

fn roundtrip(game: &Game) -> Game {
    let saved: Game = serde_json::from_value(serde_json::to_value(game).unwrap()).unwrap();
    assert!(
        &saved == game,
        "serialization changed the complete focused game"
    );
    saved
}

fn advance_retry(game: &mut Game, id: &str) {
    let mut restored = roundtrip(game);
    let response = game.apply(id, Command::Advance).unwrap();
    let accepted = game.clone();
    assert_eq!(game.apply(id, Command::Advance).unwrap(), response);
    assert!(game == &accepted, "retry changed the complete game");
    assert_eq!(restored.apply(id, Command::Advance).unwrap(), response);
    assert!(game == &restored, "restored operation diverged");
}

fn person_command(player: usize, person: WorkerRef, space: &str) -> Command {
    match person {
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
    }
}

#[track_caller]
fn progress(game: &mut Game, reserved: &[&str]) {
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
    if let Some(feeding) = game.feeding_observation() {
        apply(
            game,
            Command::Feed {
                player: feeding.player,
                food: feeding.required.min(feeding.available_food),
            },
        );
        return;
    }
    if game.state.lifecycle.is_empty() {
        if let Some(pending) = &game.state.pending {
            let player = pending.player;
            if pending.stage == Stage::FamilyGrowthChoice {
                let destinations = game.pending_growth_destinations(pending);
                assert!(
                    !destinations.is_empty(),
                    "actual growth lost its destination"
                );
                let command = if destinations.len() == 1 {
                    Command::Advance
                } else {
                    Command::ChooseFamilyGrowthDestination {
                        player,
                        destination: FamilyGrowthDestination::Supply,
                    }
                };
                apply(game, command);
                return;
            }
            if pending.stage == Stage::ActionChoice {
                let command = match pending.space.as_str() {
                    "plow_field" => Command::ChooseFarm {
                        wood_substitution: None,
                        construction_payment: None,
                        player,
                        plan: farm::FarmPlan::Plow {
                            cells: vec![game.state.players[player].farm.legal_field_cells()[0]],
                            source: ploughs::PlowSource::Ordinary,
                        },
                        room_costs: vec![],
                        wood_carver: None,
                        decline_hedge_keeper: false,
                        renovation_cost: None,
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
            let player = game.state.current_player.unwrap();
            if game.active_work_movement_window().is_some() {
                apply(game, Command::FinishWorkMovements { player });
                return;
            }
            let person = game.state.players[player]
                .people()
                .into_iter()
                .find(|&person| {
                    game.person_availability(player, person)
                        .unwrap()
                        .is_available()
                })
                .expect("an available real filler person");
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
                "stone_1",
                "stone_2",
                "vegetable",
            ] {
                if reserved.contains(&space)
                    || !game
                        .state
                        .spaces
                        .iter()
                        .any(|candidate| candidate.id == space)
                    || !game.space_occupants(space).is_empty()
                {
                    continue;
                }
                let command = person_command(player, person, space);
                if game
                    .apply(&format!("jack-newer-filler-{}", game.ledger.len()), command)
                    .is_ok()
                {
                    return;
                }
            }
            panic!(
                "no unreserved filler space in round {} for player {player}",
                game.state.round
            );
        }
    }
    apply(game, Command::Advance);
}

#[track_caller]
fn until_reserved(game: &mut Game, reserved: &[&str], stop: impl Fn(&Game) -> bool) {
    for _ in 0..2_000 {
        if stop(game) {
            return;
        }
        progress(game, reserved);
    }
    panic!(
        "Jack interaction boundary: round {}, phase {:?}, player {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.current_player,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}

#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    until_reserved(game, &[], stop);
}

// These focused fixtures inject hands, stock and physical activations. Borrowing,
// payments, placements, skipped turns, births and harvests then use real commands.
fn fixture(copied: CardId, own: &[CardId], foreign: &[CardId], hand: &[CardId]) -> Game {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table =
        CardTable::new([
            std::iter::once(CardId::JackOfAllTrades)
                .chain(own.iter().copied().filter(|&card| {
                    cards::metadata(card).kind != cards::CardKind::MajorImprovement
                }))
                .chain(hand.iter().copied())
                .collect(),
            std::iter::once(copied)
                .chain(foreign.iter().copied())
                .collect(),
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 40),
            (Good::Wood, 20),
            (Good::Reed, 20),
            (Good::Clay, 20),
            (Good::Stone, 10),
        ]);
    }
    activate(&mut game, 0, CardId::JackOfAllTrades);
    for &card in own {
        activate(&mut game, 0, card);
    }
    activate(&mut game, 1, copied);
    for &card in foreign {
        activate(&mut game, 1, card);
    }
    game
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let conditions = game.card_play_conditions(player, fee);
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
    farm_actions::pay_inventory(
        &mut game.state.players[player].inventory,
        &prepared.quote().pay,
    )
    .unwrap();
    let event = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(
            prepared,
            event,
            conditions.farm,
            cards::CardPlayTiming::Ordinary,
        )
        .unwrap();
    game.create_card_action_space(player, card, event).unwrap();
}

fn add_rooms(game: &mut Game, player: usize, total: usize) {
    while game.state.players[player].farm.room_count() < total {
        let cell = game.state.players[player].farm.legal_room_cells()[0];
        let (farm, cost) = game.state.players[player]
            .farm
            .plan(farm::FarmPlan::Build {
                rooms: vec![cell],
                stables: vec![],
            })
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[player].inventory, &cost).unwrap();
        game.state.players[player].farm = farm;
    }
}

fn acquire_at_rest(game: &mut Game, card: CardId) -> OccupationLease {
    let food = amount(game, 0, Good::Food);
    choose_borrow(game, card);
    assert!(
        game.state.card_table.occupation_lease().is_none(),
        "selection is not payment"
    );
    until(game, settled);
    assert_eq!(amount(game, 0, Good::Food), food - 1);
    let lease = borrowed(game);
    assert_eq!(lease.source.copied.card, card);
    lease
}

fn births(game: &Game) -> Vec<&TraceEntry> {
    game.state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::FamilyGrowBody)
        .collect()
}

fn hero_pay_body(game: &Game) -> bool {
    game.state.lifecycle.front().is_some_and(|step| step.event.boundary.is_none()
        && matches!(&step.effect, LifecycleEffect::PayAbility { source, .. } if source.card() == CardId::Hero))
}

#[test]
fn cz_jack_excludes_physical_minors_and_bureaucrat_at_the_boundary() {
    let jack = PhysicalRuleSource {
        card: CardId::JackOfAllTrades,
        owner: 0,
        activation_event_id: 10,
    };
    for card in [
        CardId::Golem,
        CardId::Bible,
        CardId::HungerWall,
        CardId::VenusFigure,
        CardId::Bureaucrat,
    ] {
        assert!(!crate::occupation_sources::borrowable(card));
        let source = BorrowedRuleSource {
            jack,
            copied: PhysicalRuleSource {
                card,
                owner: 1,
                activation_event_id: 20,
            },
            event_id: 30,
        };
        assert!(source.validate().is_err());
        assert!(
            serde_json::from_value::<BorrowedRuleSource>(serde_json::to_value(source).unwrap())
                .is_err()
        );
    }
}

#[test]
fn cz_jack_newer_hero_pays_for_an_actual_birth_and_preserves_independent_history_across_real_leases()
 {
    let mut game = fixture(CardId::Hero, &[], &[], &[]);
    add_rooms(&mut game, 0, 4);
    add_rooms(&mut game, 1, 3);
    game.state.players[0].inventory.insert(Good::Boar, 2);
    game.state.players[1].inventory.insert(Good::Boar, 1);
    let lease = acquire_at_rest(&mut game, CardId::Hero);
    let food = amount(&game, 0, Good::Food);
    let initial_trace = game.state.trace.len();
    let growth = effect(&game, 0, CardId::Hero).expect("live copied Hero");
    apply(&mut game, growth);
    until(&mut game, hero_pay_body);
    assert_eq!(amount(&game, 0, Good::Boar), 2);
    advance_retry(&mut game, "copied-hero-boar");
    assert_eq!(amount(&game, 0, Good::Boar), 1);
    until(&mut game, |game| stage(game, Stage::FamilyGrowBody));
    assert!(births(&game).is_empty());
    advance_retry(&mut game, "copied-hero-birth");
    until(&mut game, settled);
    assert_eq!(
        amount(&game, 0, Good::Food),
        food,
        "copying Hero never repeats its on-play Food3"
    );
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert_eq!(births(&game).len(), 1);
    assert_eq!(
        births(&game)[0].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::Hero
        }
    );
    assert!(births(&game)[0].action_cause.is_none());
    assert!(
        game.state.trace[initial_trace..]
            .iter()
            .all(|entry| !matches!(
                entry.stage,
                Stage::WorkerPlaceBody | Stage::ActionUseBody | Stage::CardBody
            ))
    );
    let payments: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| {
        event.boundary.is_none()
            && matches!((&event.subject, &event.result),
                (Some(LifecycleSubject::AbilityPayment { source, goods: paid }), Some(LifecycleResult::Payment { goods: result }))
                    if source.source == lease.rule_source() && paid == &goods(&[(Good::Boar, 1)]) && paid == result)
    }).collect();
    assert_eq!(payments.len(), 1);
    assert_eq!(payments[0].actor, Some(0));
    assert_eq!(game.source_uses(lease.rule_source().use_key()), 1);
    let physical = RuleSource::Physical {
        source: lease.source.copied,
    };
    assert_eq!(game.source_uses(physical.use_key()), 0);
    assert!(
        effect(&game, 1, CardId::Hero).is_some(),
        "the original owner has its own allowance"
    );
    until(&mut game, |game| ready(game, 2, 0));
    assert!(game.state.card_table.occupation_lease().is_none());
    let next = acquire_at_rest(&mut game, CardId::Hero);
    assert_ne!(next.source.event_id, lease.source.event_id);
    assert_eq!(next.rule_source().use_key(), lease.rule_source().use_key());
    assert!(
        effect(&game, 0, CardId::Hero).is_none(),
        "a spare boar and room cannot renew the borrowed once-per-game use"
    );
    assert_eq!(amount(&game, 0, Good::Boar), 1);
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    let original_growth = effect(&game, 1, CardId::Hero).expect("independent physical Hero");
    apply(&mut game, original_growth);
    until(&mut game, settled);
    assert_eq!(game.state.players[1].workers.len(), 3);
    assert_eq!(amount(&game, 1, Good::Boar), 0);
    assert_eq!(game.source_uses(physical.use_key()), 1);
    assert_eq!(game.source_uses(next.rule_source().use_key()), 1);
}

#[test]
fn cz_jack_newer_hero_rechecks_the_exact_lease_before_boar_payment_choice_and_birth() {
    let mut game = fixture(CardId::Hero, &[], &[], &[]);
    add_rooms(&mut game, 0, 3);
    game.state.players[0].inventory.insert(Good::Boar, 2);
    let lease = acquire_at_rest(&mut game, CardId::Hero);
    let growth = effect(&game, 0, CardId::Hero).unwrap();
    apply(&mut game, growth);
    until(&mut game, hero_pay_body);
    for fault in 0..4 {
        let mut stale = game.clone();
        invalidate_hero_lease(&mut stale, lease, fault);
        reject(&mut stale, Command::Advance);
        assert_eq!(amount(&stale, 0, Good::Boar), 2);
        assert!(births(&stale).is_empty());
    }
    until(&mut game, |game| stage(game, Stage::FamilyGrowthChoice));
    assert_eq!(amount(&game, 0, Good::Boar), 1);
    let mut stale_choice = game.clone();
    renew_lease(&mut stale_choice, lease);
    assert!(
        stale_choice
            .pending_growth_destinations(stale_choice.state.pending.as_ref().unwrap())
            .is_empty()
    );
    reject(&mut stale_choice, Command::Advance);
    until(&mut game, |game| stage(game, Stage::FamilyGrowBody));
    for fault in 0..4 {
        let mut stale = game.clone();
        invalidate_hero_lease(&mut stale, lease, fault);
        reject(&mut stale, Command::Advance);
        assert_eq!(
            amount(&stale, 0, Good::Boar),
            1,
            "already successful payment remains paid"
        );
        assert!(births(&stale).is_empty());
    }
}

#[test]
fn cz_jack_newer_copied_hero_resumes_a_real_foreign_delayed_guest_offer() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![CardId::Hero, CardId::Keg],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 40), (Good::Wood, 20), (Good::Reed, 20)]);
    }
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 1, CardId::Hero);
    add_rooms(&mut game, 0, 3);
    game.state.players[0].inventory.insert(Good::Boar, 1);
    until_reserved(&mut game, &["starting_player"], |game| ready(game, 1, 1));
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Keg,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| {
        game.state
            .card_table
            .successful_plays()
            .any(|played| played.owner == 1 && played.card == CardId::Keg)
            && game.state.players[1].guest_workers.iter().any(|guest| {
                guest.round == 1
                    && guest.timing
                        == worker_availability::GuestPlacementTiming::AfterOrdinaryPeople
                    && guest.use_decision == worker_availability::GuestUseDecision::Undecided
            })
            && timing_key(game, CardId::JackOfAllTrades).is_some()
            && game.timing_observation().is_some_and(|timing| {
                timing.operation.target == "action-use" && timing.boundary == Boundary::Before
            })
            && !(0..PLAYER_COUNT).any(|player| game.has_unplaced_worker(player))
    });
    choose_borrow(&mut game, CardId::Hero);
    until(&mut game, |game| game.delayed_guest_offer().is_some());
    let lease = borrowed(&game);
    assert!(matches!(lease.expiry, LeaseExpiry::WorkTurnEnd { .. }));
    let offer = game.delayed_guest_offer().unwrap();
    assert_eq!(offer.0, 1);
    let pending = game.state.pending.clone();
    let lifecycle = game.state.lifecycle.clone();
    let actor = game.state.current_player;
    let guests = game.state.players[1].guest_workers.clone();
    let growth =
        effect(&game, 0, CardId::Hero).expect("copied Hero coexists with the real guest decision");
    assert!(game.legal_actions_for(0).unwrap().contains(&growth));
    apply(&mut game, growth);
    until(&mut game, |game| {
        game.delayed_guest_offer() == Some(offer) && births(game).len() == 1
    });
    assert!(
        game.state.pending == pending,
        "copied growth changed the suspended pending action"
    );
    assert!(
        game.state.lifecycle == lifecycle,
        "copied growth changed the suspended lifecycle"
    );
    assert_eq!(game.state.current_player, actor);
    assert!(
        game.state.players[1].guest_workers == guests,
        "copied growth changed the guest's decision"
    );
    assert_eq!(amount(&game, 0, Good::Boar), 0);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert_eq!(borrowed(&game), lease);
    apply(
        &mut game,
        Command::ChooseDelayedGuest {
            player: offer.0,
            guest: offer.1,
            use_guest: false,
        },
    );
    until(&mut game, settled);
    assert_eq!(
        game.state.players[1].guest_workers[offer.1].use_decision,
        worker_availability::GuestUseDecision::Declined
    );
    assert!(game.state.card_table.occupation_lease().is_none());
}

#[test]
fn cz_jack_newer_robber_borrows_before_the_real_skip_and_expires_at_its_handoff() {
    let mut game = fixture(CardId::Robber, &[], &[], &[]);
    let food = amount(&game, 0, Good::Food);
    let wood = amount(&game, 0, Good::Wood);
    let original_stock = game.state.players[1].inventory.clone();
    let lease = acquire_at_rest(&mut game, CardId::Robber);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 0
        }
    );
    let command = game.skip_work_turn_choices(0).into_iter().find(|command| matches!(command, Command::SkipWorkTurn { source, good: Good::Wood, .. } if *source == lease.rule_source())).expect("copied Robber is an actual available skip");
    let people = game.state.players[0].workers.clone();
    let trace = game.state.trace.clone();
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(step.effect, LifecycleEffect::SkipWorkTurn { .. })
        })
    });
    let bound = borrowed(&game);
    let parent = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .parent_event_id
        .unwrap();
    assert_eq!(bound.expiry, LeaseExpiry::WorkTurnEnd { event_id: parent });
    assert_eq!(bound.source, lease.source);
    let mut stale = game.clone();
    renew_lease(&mut stale, bound);
    reject(&mut stale, Command::Advance);
    advance_retry(&mut game, "copied-robber-body");
    until(&mut game, settled);
    assert_eq!(game.state.current_player, Some(1));
    assert!(
        game.state.players[0].workers == people,
        "skip moved a person"
    );
    assert!(
        game.state.trace == trace,
        "skip created placement, movement or action-use facts"
    );
    assert_eq!(amount(&game, 0, Good::Food), food - 1);
    assert_eq!(amount(&game, 0, Good::Wood), wood + 1);
    assert!(
        game.state.players[1].inventory == original_stock,
        "borrower reward changed owner stock"
    );
    assert!(game.state.card_table.occupation_lease().is_none());
    assert_eq!(game.source_uses(lease.rule_source().use_key()), 1);
    assert_eq!(
        game.source_uses(
            RuleSource::Physical {
                source: lease.source.copied
            }
            .use_key()
        ),
        0
    );
    assert_eq!(game.skip_work_turn_choices(1).len(), 2);
    let skipped: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::WorkTurnSkipped { .. }))
        })
        .collect();
    assert_eq!(skipped.len(), 1);
    assert!(
        matches!(skipped[0].result, Some(LifecycleResult::WorkTurnSkipped { source, good: Good::Wood }) if source == lease.rule_source())
    );
    until(&mut game, |game| ready(game, 1, 0));
    let mut replacement = game.clone();
    // Replacing a lease in the same round is an administrative stale-proof fixture.
    renew_lease(&mut replacement, lease);
    assert!(
        replacement.skip_work_turn_choices(0).is_empty(),
        "a new lease cannot erase this round's successful skip"
    );
    roundtrip(&game);
}

#[test]
fn cz_jack_newer_golem_keeps_one_live_woodcutter_lease_through_two_actual_uses() {
    let mut game = fixture(
        CardId::Woodcutter,
        &[CardId::CookingHearth4],
        &[],
        &[CardId::Golem],
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Golem,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| ready(game, 2, 0));
    let lease = acquire_at_rest(&mut game, CardId::Woodcutter);
    let wood = amount(&game, 0, Good::Wood);
    let owner_wood = amount(&game, 1, Good::Wood);
    let stock = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "forest")
        .unwrap()
        .accumulation[&Good::Wood];
    let start = game.state.trace.len();
    let person = game
        .worker_identity(0, WorkerRef::Family { index: 0 })
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(step.effect, LifecycleEffect::RefillGolemAction { .. })
        })
    });
    assert_eq!(borrowed(&game).source, lease.source);
    assert_eq!(amount(&game, 0, Good::Wood), wood + stock + 1);
    advance_retry(&mut game, "copied-woodcutter-golem-refill");
    until(&mut game, settled);
    let trace = &game.state.trace[start..];
    assert_eq!(
        trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
            .count(),
        1
    );
    let uses: Vec<_> = trace
        .iter()
        .filter(|entry| {
            entry.stage == Stage::ActionUseAfter
                && entry
                    .action_use
                    .as_ref()
                    .is_some_and(|fact| fact.placement.is_some())
        })
        .collect();
    assert_eq!(uses.len(), 2);
    assert_ne!(uses[0].operation, uses[1].operation);
    assert_ne!(uses[0].action_cause, uses[1].action_cause);
    assert_eq!(uses[0].work_turn, uses[1].work_turn);
    assert_eq!(
        game.worker_identity(0, WorkerRef::Family { index: 0 }),
        Some(person)
    );
    assert_eq!(amount(&game, 0, Good::Wood), wood + stock + 3 + 2);
    assert_eq!(amount(&game, 1, Good::Wood), owner_wood);
    let receipts: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, goods: received, .. }) if source.source == lease.rule_source() && received == &goods(&[(Good::Wood, 1)]))).collect();
    assert_eq!(receipts.len(), 2);
    assert_ne!(receipts[0].operation, receipts[1].operation);
    assert_eq!(receipts[0].actor, Some(0));
    assert_eq!(receipts[1].actor, Some(0));
    assert!(game.state.card_table.occupation_lease().is_none());
}

#[test]
fn cz_jack_newer_last_card_person_opens_a_paid_acrobat_movement_before_work_phase_end() {
    let mut game = Game::new(41, 2).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![CardId::FamilySingers, CardId::Acrobat],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 40), (Good::Wood, 20), (Good::Reed, 20)]);
    }
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 1, CardId::FamilySingers);
    activate(&mut game, 1, CardId::Acrobat);
    let reserved = ["p5_build_room_or_traveling_players", "grain_seeds"];
    until_reserved(&mut game, &reserved, |game| ready(game, 1, 0));
    let moving_person = game
        .worker_identity(0, WorkerRef::Family { index: 0 })
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    until_reserved(&mut game, &reserved, |game| {
        stage(game, Stage::ActionChoice)
    });
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    until_reserved(&mut game, &reserved, |game| {
        ready(game, 1, 1) && game.state.players[1].workers[0].is_some()
    });
    assert_eq!(game.state.current_player, Some(1));
    assert!((0..PLAYER_COUNT).all(|player| player == 1 || !game.has_unplaced_worker(player)));
    let card_person = game
        .worker_identity(1, WorkerRef::Family { index: 1 })
        .unwrap();
    let physical = game
        .state
        .card_table
        .physical_rule_source(1, CardId::FamilySingers)
        .unwrap();
    let original_owner_inventory = game.state.players[1].inventory.clone();
    let card_trace_start = game.state.trace.len();
    let prior_snapshot = match &game.state.round_context.work_movements {
        work_movements::WorkMovementPhase::Awaiting {
            last_placement: Some(snapshot),
        } => snapshot.clone(),
        _ => panic!("a real preceding board placement must have frozen the board"),
    };
    apply(
        &mut game,
        Command::PlacePersonOnCard {
            player: 1,
            worker: WorkerRef::Family { index: 1 },
            card: CardId::FamilySingers,
        },
    );
    until_reserved(&mut game, &reserved, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "worker-place"
                && step.event.boundary == Some(Boundary::After)
                && matches!(step.event.subject, Some(LifecycleSubject::CardWorkerPlacement { source: RuleSource::Physical { source }, person }) if source == physical && person == card_person)
        })
    });
    assert!(!(0..PLAYER_COUNT).any(|player| game.has_unplaced_worker(player)));
    let card_placement = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .clone();
    let frozen = match &game.state.round_context.work_movements {
        work_movements::WorkMovementPhase::Awaiting {
            last_placement: Some(snapshot),
        } => snapshot.clone(),
        _ => panic!("the actual final card placement must retain its board snapshot"),
    };
    assert_eq!(frozen.player, 1);
    assert!(
        frozen.occupants == prior_snapshot.occupants,
        "card placement changed board occupants"
    );
    advance_retry(&mut game, "last-card-placement-after");
    let (player, _) = timing_key(&game, CardId::JackOfAllTrades)
        .expect("the final real card placement must offer Jack before movement claims freeze");
    assert_eq!(player, 0);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation, card_placement);
    assert_eq!(timing.boundary, Boundary::After);
    let food = amount(&game, 0, Good::Food);
    choose_borrow(&mut game, CardId::Acrobat);
    assert!(
        game.state.card_table.occupation_lease().is_none(),
        "selection is not payment"
    );
    until_reserved(&mut game, &reserved, |game| {
        game.active_work_movement_window().is_some() && game.state.current_player == Some(0)
    });
    let lease = borrowed(&game);
    assert_eq!(lease.source.copied.card, CardId::Acrobat);
    assert_eq!(lease.source.copied.owner, 1);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::WorkPhaseEnd {
            event_id: game.state.round_context.work_id
        }
    );
    assert_eq!(amount(&game, 0, Good::Food), food - 1);
    let window = game.active_work_movement_window().unwrap();
    assert!(
        window.last_placement == frozen,
        "borrowing replaced the frozen final placement"
    );
    assert!(window.claims.iter().any(|claim| {
        claim.player == 0
            && claim.worker.identity() == WorkerIdentity::Family { index: 0 }
            && claim.source == lease.rule_source()
            && claim.from == "p5_build_room_or_traveling_players"
    }));
    assert!(
        game.state.trace[card_trace_start..]
            .iter()
            .all(|event| !matches!(
                event.stage,
                Stage::WorkerPlaceBody | Stage::ActionUseBody | Stage::ActionUseAfter
            )),
        "card placement synthesized a board action"
    );
    let placements: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| {
        event.operation == card_placement && event.boundary.is_none()
            && matches!(event.result, Some(LifecycleResult::CardWorkerPlacement { source: RuleSource::Physical { source }, person, bonus_points: 1 }) if source == physical && person == card_person)
    }).collect();
    assert_eq!(placements.len(), 1);
    assert_eq!(placements[0].actor, Some(1));
    assert!(placements[0].action_cause.is_none());
    assert!(
        game.state.players[1].inventory == original_owner_inventory,
        "borrowing charged the physical occupation owner"
    );
    let original_card_location = game
        .person_on_card(1, WorkerRef::Family { index: 1 })
        .unwrap();
    assert_eq!(original_card_location.card, CardId::FamilySingers);
    assert_eq!(original_card_location.owner, 1);
    assert_eq!(
        original_card_location.event_id,
        physical.activation_event_id
    );
    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 0,
            source: CardId::Acrobat,
            space: "grain_seeds".into(),
        },
    );
    until_reserved(&mut game, &reserved, |game| {
        game.state.trace[card_trace_start..]
            .iter()
            .any(|event| event.stage == Stage::WorkerMoveBody)
    });
    let movements: Vec<_> = game.state.trace[card_trace_start..]
        .iter()
        .filter(|event| event.stage == Stage::WorkerMoveBody)
        .collect();
    assert_eq!(movements.len(), 1);
    let event = movements[0];
    assert_eq!(event.actor, 0);
    assert_ne!(
        Some(event.work_turn.event_id),
        card_placement.parent_event_id
    );
    let use_fact = event.action_use.as_ref().unwrap();
    assert!(use_fact.placement.is_none());
    let movement = use_fact.movement.as_ref().unwrap();
    assert_eq!(movement.source, lease.rule_source());
    assert_eq!(
        movement.work_phase_event_id,
        game.state.round_context.work_id
    );
    assert_eq!(
        movement.worker.identity(),
        WorkerIdentity::Family { index: 0 }
    );
    assert_eq!(movement.from, "p5_build_room_or_traveling_players");
    assert_eq!(movement.to, "grain_seeds");
    assert_eq!(
        game.worker_identity(0, WorkerRef::Family { index: 0 }),
        Some(moving_person)
    );
    assert_eq!(
        game.state.players[0].workers[0].as_deref(),
        Some("grain_seeds")
    );
    assert_eq!(
        game.person_on_card(1, WorkerRef::Family { index: 1 }),
        Some(original_card_location)
    );
    assert_eq!(
        game.worker_identity(1, WorkerRef::Family { index: 1 }),
        Some(card_person)
    );
    until_reserved(&mut game, &reserved, |game| ready(game, 2, 2));
    assert!(game.state.card_table.occupation_lease().is_none());
    assert_eq!(
        game.state.trace[card_trace_start..]
            .iter()
            .filter(|event| event.stage == Stage::WorkerMoveBody)
            .count(),
        1
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        event.operation == card_placement && event.boundary.is_none()
            && matches!(event.result, Some(LifecycleResult::CardWorkerPlacement { source: RuleSource::Physical { source }, person, bonus_points: 1 }) if source == physical && person == card_person)
    }));
    roundtrip(&game);
}

fn last_card_keg_decision_keeps_only_the_actual_final_movement(use_guest: bool) {
    let mut game = Game::new(41, 2).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![CardId::FamilySingers, CardId::Acrobat, CardId::Keg],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 40), (Good::Wood, 20), (Good::Reed, 20)]);
    }
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 1, CardId::FamilySingers);
    activate(&mut game, 1, CardId::Acrobat);
    let reserved = [
        "p5_build_room_or_traveling_players",
        "grain_seeds",
        "starting_player",
        "p5_reed_stone_wood",
    ];
    until_reserved(&mut game, &reserved, |game| ready(game, 1, 0));
    let moving_person = game
        .worker_identity(0, WorkerRef::Family { index: 0 })
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    until_reserved(&mut game, &reserved, |game| {
        stage(game, Stage::ActionChoice)
    });
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    until_reserved(&mut game, &reserved, |game| ready(game, 1, 1));
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until_reserved(&mut game, &reserved, |game| {
        stage(game, Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Keg,
            cost: CostChoice::Resources,
        },
    );
    until_reserved(&mut game, &reserved, |game| ready(game, 1, 1));
    assert_eq!(
        game.state
            .card_table
            .successful_plays()
            .filter(|played| played.owner == 1 && played.card == CardId::Keg)
            .count(),
        1
    );
    assert!(
        !game
            .state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Keg)
    );
    assert_eq!(game.state.players[1].guest_workers.len(), 1);
    assert_eq!(
        game.state.players[1].guest_workers[0].use_decision,
        worker_availability::GuestUseDecision::Undecided
    );
    assert!((0..PLAYER_COUNT).all(|player| player == 1 || !game.has_unplaced_worker(player)));
    let physical = game
        .state
        .card_table
        .physical_rule_source(1, CardId::FamilySingers)
        .unwrap();
    let card_person = game
        .worker_identity(1, WorkerRef::Family { index: 1 })
        .unwrap();
    apply(
        &mut game,
        Command::PlacePersonOnCard {
            player: 1,
            worker: WorkerRef::Family { index: 1 },
            card: CardId::FamilySingers,
        },
    );
    until_reserved(&mut game, &reserved, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
        step.event.operation.target == "worker-place" && step.event.boundary == Some(Boundary::After)
            && matches!(step.event.subject, Some(LifecycleSubject::CardWorkerPlacement { source: RuleSource::Physical { source }, person }) if source == physical && person == card_person)
    })
    });
    assert!(!(0..PLAYER_COUNT).any(|player| game.has_unplaced_worker(player)));
    let card_placement = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .clone();
    advance_retry(
        &mut game,
        if use_guest {
            "last-card-keg-accepted-after"
        } else {
            "last-card-keg-declined-after"
        },
    );
    assert!(
        timing_key(&game, CardId::JackOfAllTrades).is_some(),
        "the last real card placement must offer borrowing before the real guest decision"
    );
    let food = amount(&game, 0, Good::Food);
    choose_borrow(&mut game, CardId::Acrobat);
    assert!(game.state.card_table.occupation_lease().is_none());
    until_reserved(&mut game, &reserved, |game| {
        game.delayed_guest_offer().is_some()
    });
    let offer = game.delayed_guest_offer().unwrap();
    assert_eq!(offer, (1, 0));
    assert!(!game.has_ordinary_people());
    let paid = borrowed(&game);
    assert_eq!(paid.source.copied.card, CardId::Acrobat);
    assert_eq!(amount(&game, 0, Good::Food), food - 1);
    game = roundtrip(&game);
    let decision = Command::ChooseDelayedGuest {
        player: offer.0,
        guest: offer.1,
        use_guest,
    };
    assert!(game.legal_actions_for(1).unwrap().contains(&decision));
    apply(&mut game, decision);
    if use_guest {
        until_reserved(&mut game, &reserved, |game| ready(game, 1, 1));
        assert_eq!(
            game.state.players[1].guest_workers[0].use_decision,
            worker_availability::GuestUseDecision::Accepted
        );
        assert!(
            game.state.card_table.occupation_lease().is_none(),
            "the previous person's paid copy must expire before an accepted guest's new turn"
        );
        let trace_start = game.state.trace.len();
        apply(
            &mut game,
            Command::PlaceGuest {
                player: 1,
                guest: 0,
                space: "p5_reed_stone_wood".into(),
            },
        );
        until_reserved(&mut game, &reserved, |game| {
            settled(game) && game.state.phase == Phase::WorkPhaseComplete
        });
        let placements: Vec<_> = game.state.trace[trace_start..]
            .iter()
            .filter(|event| {
                event.stage == Stage::WorkerPlaceBody
                    && event.actor == 1
                    && event
                        .action_use
                        .as_ref()
                        .and_then(|fact| fact.placement)
                        .is_some_and(|fact| fact.worker == WorkerRef::Guest { index: 0 })
            })
            .collect();
        assert_eq!(placements.len(), 1);
        assert_ne!(
            Some(placements[0].work_turn.event_id),
            card_placement.parent_event_id
        );
        assert_eq!(
            game.state.players[1].guest_workers[0].space.as_deref(),
            Some("p5_reed_stone_wood")
        );
        assert_eq!(
            game.state.players[0].workers[0].as_deref(),
            Some("p5_build_room_or_traveling_players")
        );
        assert!(
            !game
                .state
                .trace
                .iter()
                .any(|event| event.stage == Stage::WorkerMoveBody && event.actor == 0),
            "the earlier person's copy created a movement after the guest's new turn"
        );
    } else {
        until_reserved(&mut game, &reserved, |game| {
            game.active_work_movement_window().is_some() && game.state.current_player == Some(0)
        });
        assert_eq!(
            game.state.players[1].guest_workers[0].use_decision,
            worker_availability::GuestUseDecision::Declined
        );
        let lease = borrowed(&game);
        assert_eq!(lease.source, paid.source);
        assert_eq!(
            lease.expiry,
            LeaseExpiry::WorkPhaseEnd {
                event_id: game.state.round_context.work_id
            }
        );
        apply(
            &mut game,
            Command::MoveFamily {
                player: 0,
                worker: 0,
                source: CardId::Acrobat,
                space: "grain_seeds".into(),
            },
        );
        until_reserved(&mut game, &reserved, |game| {
            game.state
                .trace
                .iter()
                .any(|event| event.stage == Stage::WorkerMoveBody && event.actor == 0)
        });
        let movements: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::WorkerMoveBody && event.actor == 0)
            .collect();
        assert_eq!(movements.len(), 1);
        let movement = movements[0]
            .action_use
            .as_ref()
            .unwrap()
            .movement
            .as_ref()
            .unwrap();
        assert_eq!(movement.source, paid.rule_source());
        assert_eq!(
            movement.worker.identity(),
            WorkerIdentity::Family { index: 0 }
        );
        assert_eq!(movement.from, "p5_build_room_or_traveling_players");
        assert_eq!(movement.to, "grain_seeds");
        assert_eq!(
            game.worker_identity(0, WorkerRef::Family { index: 0 }),
            Some(moving_person)
        );
        assert_eq!(
            game.state.players[0].workers[0].as_deref(),
            Some("grain_seeds")
        );
        until_reserved(&mut game, &reserved, |game| {
            settled(game) && game.state.phase == Phase::WorkPhaseComplete
        });
    }
    assert_eq!(
        game.person_on_card(1, WorkerRef::Family { index: 1 })
            .unwrap()
            .event_id,
        physical.activation_event_id
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| event.operation == card_placement && event.boundary.is_none()
        && matches!(event.result, Some(LifecycleResult::CardWorkerPlacement { source: RuleSource::Physical { source }, person, bonus_points: 1 }) if source == physical && person == card_person)));
    until_reserved(&mut game, &reserved, |game| ready(game, 2, 1));
    assert!(game.state.card_table.occupation_lease().is_none());
    assert_eq!(amount(&game, 0, Good::Food), food - 1);
    roundtrip(&game);
}

#[test]
fn cz_jack_newer_last_card_keg_decision_distinguishes_declined_movement_from_an_accepted_new_turn()
{
    last_card_keg_decision_keeps_only_the_actual_final_movement(false);
    last_card_keg_decision_keeps_only_the_actual_final_movement(true);
}

#[test]
fn cz_jack_newer_copied_acrobat_moves_a_real_bible_person_and_preserves_physical_wall_clay() {
    let mut game = fixture(
        CardId::Acrobat,
        &[CardId::Bible],
        &[CardId::HungerWall],
        &[],
    );
    let reserved = [
        "p5_build_room_or_traveling_players",
        "grain_seeds",
        "reed_bank",
    ];
    until(&mut game, |game| ready(game, 4, 0));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "reed_bank".into(),
        },
    );
    until_reserved(&mut game, &reserved, |game| ready(game, 4, 0));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    until_reserved(&mut game, &reserved, |game| {
        stage(game, Stage::ActionChoice)
    });
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    until_reserved(&mut game, &reserved, |game| {
        timing_key(game, CardId::JackOfAllTrades).is_some()
            && game.timing_observation().is_some_and(|timing| {
                timing.operation.target == "action-use" && timing.boundary == Boundary::End
            })
            && !(0..PLAYER_COUNT).any(|player| game.has_unplaced_worker(player))
    });
    choose_borrow(&mut game, CardId::Acrobat);
    until_reserved(&mut game, &reserved, |game| {
        game.active_work_movement_window().is_some() && game.state.current_player == Some(0)
    });
    let lease = borrowed(&game);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::WorkPhaseEnd {
            event_id: game.state.round_context.work_id
        }
    );
    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 1,
            source: CardId::Acrobat,
            space: "grain_seeds".into(),
        },
    );
    until_reserved(&mut game, &reserved, |game| {
        game.state.trace.iter().any(|entry| {
            entry.stage == Stage::WorkerMoveBody
                && entry.actor == 0
                && entry
                    .action_use
                    .as_ref()
                    .and_then(|fact| fact.movement.as_ref())
                    .is_some_and(|movement| movement.source == lease.rule_source())
        })
    });
    assert_eq!(
        game.state.players[0].workers[1].as_deref(),
        Some("grain_seeds")
    );
    until_reserved(&mut game, &reserved, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert!(game.state.card_table.occupation_lease().is_none());
    let movements: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::WorkerMoveBody && entry.actor == 0)
        .collect();
    assert_eq!(movements.len(), 1);
    let movement = movements[0]
        .action_use
        .as_ref()
        .unwrap()
        .movement
        .as_ref()
        .unwrap();
    assert_eq!(movement.source, lease.rule_source());
    assert_eq!(
        movement.worker.identity(),
        WorkerIdentity::Family { index: 1 }
    );
    assert_eq!(movement.from, "p5_build_room_or_traveling_players");
    assert_eq!(movement.to, "grain_seeds");
    assert!(game.state.players[0].workers.iter().all(Option::is_none));
    let needs = game.individual_feeding_requirements(0);
    assert_eq!(
        needs.iter().map(|need| need.food).collect::<Vec<_>>(),
        vec![2, 1]
    );
    assert!(
        game.individual_feeding_requirements(1)
            .iter()
            .all(|need| need.food == 2)
    );
    let source = game.hunger_wall_source().unwrap();
    assert_eq!(source.owner, 1);
    let options = game.clay_feeding_options(0);
    assert_eq!(options.len(), 1);
    assert_eq!(options[0].worker, WorkerRef::Family { index: 0 });
    let food = amount(&game, 0, Good::Food);
    let clay = amount(&game, 0, Good::Clay);
    let owner_food = amount(&game, 1, Good::Food);
    apply(
        &mut game,
        Command::FeedWithClay {
            player: 0,
            source,
            worker: WorkerRef::Family { index: 0 },
            food: 1,
        },
    );
    until_reserved(&mut game, &reserved, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 1)
    });
    assert_eq!(amount(&game, 0, Good::Clay), clay - 1);
    assert_eq!(amount(&game, 0, Good::Food), food - 1);
    assert_eq!(amount(&game, 1, Good::Food), owner_food);
    let stored = game.stored_card_goods_observations();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].goods, goods(&[(Good::Clay, 1)]));
    until(&mut game, |game| ready(game, 5, 0));
    acquire_at_rest(&mut game, CardId::Acrobat);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    until(&mut game, settled);
    assert!(game.state.card_table.occupation_lease().is_none());
    assert!(
        game.stored_card_goods_observations() == stored,
        "borrowed expiry removed physical Hunger Wall stock"
    );
}

#[test]
fn cz_jack_newer_venus_does_not_turn_a_copied_first_growth_waiver_into_a_second_room() {
    let mut game = fixture(CardId::FarmSteward, &[CardId::VenusFigure], &[], &[]);
    let (farm, cost) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial,
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
    game.state.players[0].farm = farm;
    until(&mut game, |game| ready(game, 5, 0));
    set_current_round_space_for_test(&mut game, "family_growth_then_minor");
    let lease = acquire_at_rest(&mut game, CardId::FarmSteward);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_then_minor".into(),
        },
    );
    until(&mut game, |game| {
        assert!(
            timing_key(game, CardId::VenusFigure).is_none(),
            "a copied waiver cannot offer a roomless Venus birth"
        );
        stage(game, Stage::ActionChoice)
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(births(&game).len(), 1);
    assert!(!births(&game)[0].family.as_ref().unwrap().requires_room);
    assert!(timing_key(&game, CardId::VenusFigure).is_none());
    assert_eq!(game.source_uses(lease.rule_source().use_key()), 1);
    assert_eq!(
        game.source_uses(
            RuleSource::Physical {
                source: lease.source.copied
            }
            .use_key()
        ),
        0
    );
    until(&mut game, settled);
    assert_eq!(births(&game).len(), 1);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::VenusFigure)
    );
}

#[test]
fn cz_jack_newer_venus_excludes_a_copied_hero_birth_nested_in_the_original_minor() {
    let mut game = fixture(CardId::Hero, &[CardId::VenusFigure], &[], &[]);
    add_rooms(&mut game, 0, 5);
    game.state.players[0].inventory.insert(Good::Boar, 1);
    until(&mut game, |game| ready(game, 5, 0));
    set_current_round_space_for_test(&mut game, "family_growth_then_minor");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_then_minor".into(),
        },
    );
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    assert_eq!(births(&game).len(), 1);
    let pending = game.state.pending.clone();
    let food = amount(&game, 0, Good::Food);
    choose_borrow(&mut game, CardId::Hero);
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    let lease = borrowed(&game);
    assert_eq!(amount(&game, 0, Good::Food), food - 1);
    let growth = effect(&game, 0, CardId::Hero).expect("copied Hero during the original minor");
    apply(&mut game, growth);
    until(&mut game, |game| {
        assert!(
            timing_key(game, CardId::VenusFigure).is_none(),
            "a copied Hero birth cannot offer Venus"
        );
        stage(game, Stage::ActionChoice)
    });
    assert!(
        game.state.pending == pending,
        "Hero changed the original minor continuation"
    );
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(amount(&game, 0, Good::Boar), 0);
    assert_eq!(amount(&game, 0, Good::Food), food - 1);
    let growth = births(&game);
    assert_eq!(growth.len(), 2);
    assert_eq!(
        growth[0].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::ActionSpace
    );
    assert!(growth[0].action_cause.is_some());
    assert_eq!(
        growth[1].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::Hero
        }
    );
    assert!(growth[1].action_cause.is_none());
    assert!(timing_key(&game, CardId::VenusFigure).is_none());
    assert_eq!(game.source_uses(lease.rule_source().use_key()), 1);
    until(&mut game, settled);
    assert_eq!(births(&game).len(), 2);
}
