use super::*;
use crate::occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease, RuleSource};
use crate::worker_availability::{GuestPlacementTiming, GuestUseDecision, WorkerAvailability};

#[test]
fn cz_robber_printed_definition_has_normal_fee_and_no_points() {
    let id = CardId::try_from(107011).unwrap();
    let definition = cards::card(id).expect("Robber executes");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(4));
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("robber-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |c| Command::ChooseEffect {
                    player: timing.player,
                    key: c.key,
                },
            )
    } else if game
        .state
        .pending
        .as_ref()
        .is_some_and(|p| p.stage == Stage::Handoff)
    {
        Command::Advance
    } else {
        let legal = game.legal_actions();
        ["day_laborer", "fishing", "reed_bank", "clay_pit", "grain_seeds", "p5_wood_4", "p5_clay_3", "forest", "p5_reed_stone_wood"]
            .into_iter()
            .find_map(|space| legal.iter().find(|command| matches!(command, Command::Place { space: actual, .. } if actual == space)))
            .cloned()
            .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
    };
    apply(game, command);
}

#[track_caller]
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..1_500 {
        if condition(game) {
            return;
        }
        progress(game);
    }
    panic!(
        "expected Robber boundary: round {}, phase {:?}, pending {:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|p| p.stage)
    );
}

fn settled(game: &Game) -> bool {
    game.state.lifecycle.is_empty() && game.state.pending.is_none()
}
fn finish(game: &mut Game) {
    until(game, settled);
}
fn ready(game: &Game, round: u8, player: usize) -> bool {
    game.state.round == round
        && game.state.phase == Phase::Work
        && game.state.current_player == Some(player)
        && settled(game)
}
fn activate(game: &mut Game, player: usize, card: CardId) -> u64 {
    let plan = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &goods(&[
                (Good::Food, 50),
                (Good::Wood, 50),
                (Good::Clay, 50),
                (Good::Reed, 50),
                (Good::Stone, 50),
            ]),
            cards::CostChoice::Resources,
            game.card_play_conditions(player, Some(0)),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(player);
    game.state
        .card_table
        .commit_play_with_farm(plan, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    game.create_card_action_space(player, card, event).unwrap();
    event
}
fn fixture_with_starting_player(owner: &[CardId], other: &[CardId], starting: usize) -> Game {
    let mut game = Game::new(7, starting).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = std::iter::once(CardId::Robber)
        .chain(owner.iter().copied())
        .collect();
    hands[1] = other.to_vec();
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, CardId::Robber);
    for &card in owner {
        activate(&mut game, 0, card);
    }
    for &card in other {
        activate(&mut game, 1, card);
    }
    game
}
fn fixture_with(owner: &[CardId], other: &[CardId]) -> Game {
    fixture_with_starting_player(owner, other, 0)
}
fn fixture() -> Game {
    fixture_with(&[], &[])
}
fn source(game: &Game) -> crate::occupation_sources::RuleSource {
    game.state
        .card_table
        .rule_source(0, CardId::Robber)
        .unwrap()
}

fn skip(game: &Game, good: Good) -> Command {
    Command::SkipWorkTurn {
        player: 0,
        source: source(game),
        good,
    }
}
fn body(game: &mut Game) {
    until(game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(step.effect, rounds::LifecycleEffect::SkipWorkTurn { .. })
        })
    });
}
fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("invalid-robber", command).is_err());
    assert_eq!(*game, before, "rejected skip must be atomic");
}
fn amount(game: &Game, good: Good) -> u32 {
    game.state.players[0]
        .inventory
        .get(&good)
        .copied()
        .unwrap_or(0)
}

fn assert_public_replay(game: &Game) {
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "public Robber replay changed the complete state"
    );
    assert!(
        replay.record() == record,
        "public Robber replay changed the complete record"
    );
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        let mut reconstructed = replay.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        reconstructed.undo_available_for = None;
        reconstructed.undo_barrier_warning = None;
        assert!(
            reconstructed == live,
            "viewer {viewer}: public Robber replay changed the full observation"
        );
    }
}

fn play_paid_occupation(game: &mut Game, player: usize, card: CardId) {
    let food = game.state.players[player].inventory[&Good::Food];
    let placement = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::Place { player: actor, space, .. }
            if *actor == player && space == "p5_occupation_or_family_growth")
        })
        .expect("the real paid occupation space is available");
    apply(game, placement);
    until(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        game,
        Command::ChooseCard {
            player,
            card,
            cost: cards::CostChoice::Resources,
        },
    );
    finish(game);
    assert_eq!(game.state.players[player].inventory[&Good::Food], food - 1);
    let played = game
        .state
        .trace
        .iter()
        .find_map(|event| {
            (event.actor == player && event.stage == Stage::CardBody)
                .then_some(event.card.as_ref())
                .flatten()
                .filter(|fact| fact.card == card && fact.result.is_some())
        })
        .expect("the paid occupation has a successful actual CardBody");
    assert_eq!(played.payment, goods(&[(Good::Food, 1)]));
}

fn normal_paid_borrowed_robber() -> Game {
    let (owner, user) = (2, 0);
    let mut game = Game::with_decks(0, owner, vec![cards::Deck::E, cards::Deck::Cz]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(owner)
            .unwrap()
            .contains(&CardId::Robber)
    );
    assert!(
        game.state
            .card_table
            .hand(user)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    play_paid_occupation(&mut game, owner, CardId::Robber);
    until(&mut game, |g| ready(g, 2, user));
    play_paid_occupation(&mut game, user, CardId::JackOfAllTrades);
    until(&mut game, |g| ready(g, 2, user));
    assert!(game.timing_observation().is_none());
    let owner_source = game
        .state
        .card_table
        .rule_source(owner, CardId::Robber)
        .unwrap();
    let owner_stock = game.state.players[owner].inventory.clone();
    let food = amount(&game, Good::Food);
    let borrow = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command,
            Command::ChooseEffectOption {
                player,
                option: rule_actions::EffectOption::BorrowOccupation { owner: actual_owner, card: CardId::Robber },
                ..
            } if *player == user && *actual_owner == owner))
        .expect("settled legal actions expose the exact foreign Robber borrowing command");
    apply(&mut game, borrow);
    finish(&mut game);
    assert_eq!(amount(&game, Good::Food), food - 1);
    let lease = game.state.card_table.occupation_lease().unwrap();
    assert_eq!(lease.source.copied, owner_source.physical());
    assert_eq!(lease.source.jack.owner, user);
    assert_eq!(
        lease.expiry,
        LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: user,
        }
    );
    let borrowed_source = lease.rule_source();
    assert!(matches!(borrowed_source, RuleSource::Borrowed { .. }));
    assert!(
        game.state.players[owner].inventory == owner_stock,
        "paying for the copy changed the physical owner's stock"
    );
    game
}

fn advance_saved_retry(game: &mut Game, id: &str) {
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&*game).unwrap()).unwrap();
    assert!(&saved == game, "pending skip receipt changed on save");
    let accepted = game.apply(id, Command::Advance).unwrap();
    let committed = game.clone();
    assert_eq!(game.apply(id, Command::Advance).unwrap(), accepted);
    assert!(*game == committed, "retry changed the skip receipt");
    assert_eq!(saved.apply(id, Command::Advance).unwrap(), accepted);
    assert!(*game == saved, "saved skip receipt diverged");
}

fn finish_exact_copied_receipt(game: &mut Game, source: RuleSource, good: Good) {
    until(game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "goods-receive"
                && step.event.boundary == Some(Boundary::Before)
                && matches!(step.event.subject,
                    Some(rounds::LifecycleSubject::WorkTurnSkipReceipt { source: actual, .. })
                        if actual == source)
        })
    });
    let receipt = game.state.lifecycle.front().unwrap().clone();
    let Some(rounds::LifecycleSubject::WorkTurnSkipReceipt {
        bundle_id,
        source: actual,
        skip_event_id,
        goods: earned,
    }) = &receipt.event.subject
    else {
        unreachable!()
    };
    assert_eq!(*actual, source);
    assert_eq!(*earned, goods(&[(good, 1)]));
    assert_eq!(
        receipt.event.operation.parent_event_id,
        Some(*skip_event_id)
    );
    let skip = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.operation.event_id == *skip_event_id
                && event.operation.target == "work-turn-skip"
                && event.boundary.is_none()
                && matches!(event.result, Some(rounds::LifecycleResult::WorkTurnSkipped {
                source: actual, good: actual_good
            }) if actual == source && actual_good == good)
        })
        .expect("dedicated receipt belongs to the actual successful skipped turn");
    let turn = skip.operation.parent_event_id.unwrap();
    assert_eq!(skip.actor, Some(source.user()));
    assert_eq!(skip.round, game.state.round);
    assert!(game.source_used_in_turn(source.use_key(), Some(turn)));
    assert_eq!(
        game.state.card_table.occupation_lease().unwrap().expiry,
        LeaseExpiry::WorkTurnEnd { event_id: turn }
    );
    let result = rounds::LifecycleResult::WorkTurnSkipReceipt {
        bundle_id: *bundle_id,
        source,
        skip_event_id: *skip_event_id,
        goods: earned.clone(),
    };
    for (boundary, id) in [
        (Some(Boundary::Before), "copied-receipt-before"),
        (None, "copied-receipt-body"),
        (Some(Boundary::After), "copied-receipt-after"),
    ] {
        until(game, |g| {
            g.state.lifecycle.front().is_some_and(|step| {
                step.event.operation == receipt.event.operation && step.event.boundary == boundary
            })
        });
        let step = game.state.lifecycle.front().unwrap();
        assert_eq!(step.phase, Phase::Work);
        assert_eq!(step.event.actor, Some(source.user()));
        assert_eq!(step.event.round, game.state.round);
        assert_eq!(step.event.subject, receipt.event.subject);
        assert!(step.event.action_cause.is_none());
        assert!(game.state.card_table.rule_source_live(source));
        let before = amount(game, good);
        advance_saved_retry(game, id);
        assert_eq!(amount(game, good), before + u32::from(boundary.is_none()));
    }
    let events: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| event.operation == receipt.event.operation)
        .collect();
    assert_eq!(events.len(), 3);
    assert_eq!(
        events
            .iter()
            .map(|event| event.boundary)
            .collect::<Vec<_>>(),
        [Some(Boundary::Before), None, Some(Boundary::After)]
    );
    assert!(events[0].result.is_none());
    assert_eq!(events[1].result, Some(result.clone()));
    assert_eq!(events[2].result, Some(result));
    assert!(
        events
            .iter()
            .all(|event| event.subject == receipt.event.subject)
    );
    finish(game);
}

fn normal_paid_jack_skip(good: Good) {
    let (owner, user) = (2, 0);
    let mut game = normal_paid_borrowed_robber();
    let owner_source = game
        .state
        .card_table
        .rule_source(owner, CardId::Robber)
        .unwrap();
    let owner_stock = game.state.players[owner].inventory.clone();
    let food = amount(&game, Good::Food);
    let borrowed_source = source(&game);
    let before_skip = game.state.clone();
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
            Command::SkipWorkTurn { player, source, good: actual_good }
                if *player == user && *source == borrowed_source && *actual_good == good)
        })
        .expect("the legally paid copy offers its real skipped turn");
    let accepted = game
        .apply("normal-copied-robber-skip", command.clone())
        .unwrap();
    let pending = game.clone();
    assert_eq!(
        game.apply("normal-copied-robber-skip", command).unwrap(),
        accepted
    );
    assert!(game == pending, "retry changed the pending copied skip");
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish_exact_copied_receipt(&mut game, borrowed_source, good);
    finish_exact_copied_receipt(&mut restored, borrowed_source, good);
    assert!(game == restored, "saved copied skip diverged");
    assert_eq!(
        amount(&game, Good::Food),
        food + u32::from(good == Good::Food)
    );
    assert_eq!(
        amount(&game, Good::Wood),
        before_skip.players[user]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0)
            + u32::from(good == Good::Wood)
    );
    assert!(
        game.state.players[owner].inventory == owner_stock,
        "copied skip changed the physical owner's stock"
    );
    assert!(
        game.state.players[user].workers == before_skip.players[user].workers,
        "copied skip moved a person"
    );
    assert!(
        game.state.trace == before_skip.trace,
        "copied skip invented an action or placement"
    );
    assert!(game.state.card_table.occupation_lease().is_none());
    assert_eq!(game.source_uses(borrowed_source.use_key()), 1);
    assert_eq!(game.source_uses(owner_source.use_key()), 0);
    assert_public_replay(&game);
    apply(&mut game, Command::Undo { player: user });
    assert!(
        game.state == before_skip,
        "Undo did not restore the paid copy before its skip"
    );
}

#[test]
fn cz_robber_normal_paid_jack_borrows_the_exact_settled_legal_option() {
    normal_paid_jack_skip(Good::Wood);
}

#[test]
fn cz_robber_normal_paid_jack_food_keeps_the_same_exact_receipt_claim() {
    normal_paid_jack_skip(Good::Food);
}

fn skip_waiting_for_reward(mut game: Game) -> (Game, usize) {
    let command = skip(&game, Good::Food);
    apply(&mut game, command);
    body(&mut game);
    let skip_operation = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .clone();
    apply(&mut game, Command::Advance);
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && step.event.operation.target == "goods-receive"
                && step.event.operation.parent_event_id == Some(skip_operation.event_id)
        })
    });
    let proof = game
        .state
        .lifecycle_trace
        .iter()
        .position(|event| {
            event.boundary.is_none()
                && event.operation == skip_operation
                && event.actor == Some(0)
                && event.round == game.state.round
                && matches!(event.result, Some(rounds::LifecycleResult::WorkTurnSkipped {
                source: actual, good: Good::Food
            }) if actual == source(&game))
        })
        .expect("the pending reward follows the actual successful skip Body");
    (game, proof)
}

fn actual_skip_waiting_for_reward() -> (Game, usize) {
    skip_waiting_for_reward(fixture())
}

fn reject_changed_skip_proof(change: impl FnOnce(&mut Game, usize)) {
    let (mut game, proof) = actual_skip_waiting_for_reward();
    // Only the earned proof is tampered with; the pending reward was queued by a real skip.
    change(&mut game, proof);
    let before = game.clone();
    assert!(
        game.apply("forged-skip-reward", Command::Advance).is_err(),
        "reward Body accepted a missing or mismatched successful skip proof"
    );
    assert!(
        game == before,
        "rejected skip reward changed the complete game"
    );
}

#[test]
fn cz_robber_focused_reward_rejects_removed_successful_skip_body() {
    reject_changed_skip_proof(|game, proof| {
        game.state.lifecycle_trace.remove(proof);
    });
}

#[test]
fn cz_robber_focused_reward_rejects_mismatched_skip_actor() {
    reject_changed_skip_proof(|game, proof| {
        game.state.lifecycle_trace[proof].actor = Some(1);
    });
}

#[test]
fn cz_robber_focused_reward_rejects_mismatched_skip_good() {
    reject_changed_skip_proof(|game, proof| {
        let Some(rounds::LifecycleResult::WorkTurnSkipped { good, .. }) =
            &mut game.state.lifecycle_trace[proof].result
        else {
            unreachable!()
        };
        *good = Good::Wood;
    });
}

#[test]
fn cz_robber_focused_reward_rejects_mismatched_skip_source() {
    reject_changed_skip_proof(|game, proof| {
        let Some(rounds::LifecycleResult::WorkTurnSkipped { source, .. }) =
            &mut game.state.lifecycle_trace[proof].result
        else {
            unreachable!()
        };
        let mut different = source.physical();
        different.activation_event_id += 1;
        *source = crate::occupation_sources::RuleSource::Physical { source: different };
    });
}

#[test]
fn cz_robber_actual_skip_usage_records_its_real_parent_work_turn() {
    let (game, proof) = actual_skip_waiting_for_reward();
    let operation = &game.state.lifecycle_trace[proof].operation;
    assert_eq!(operation.target, "work-turn-skip");
    let work_turn = operation
        .parent_event_id
        .expect("actual skip has a parent work turn");
    assert!(
        game.source_used_in_turn(source(&game).use_key(), Some(work_turn)),
        "successful skip usage must belong to its actual parent work turn"
    );
}

fn reject_pending_reward(game: &mut Game, fault: &str) {
    let before = game.clone();
    assert!(
        game.apply("stale-copied-skip-reward", Command::Advance)
            .is_err(),
        "{fault}: invalid copied skip reward was accepted"
    );
    assert!(
        *game == before,
        "{fault}: rejected copied skip reward changed the complete game"
    );
}

#[test]
fn cz_robber_focused_borrowed_reward_rejects_expired_renewed_and_deactivated_sources() {
    let (pending, _) = skip_waiting_for_reward(normal_paid_borrowed_robber());
    let lease = pending.state.card_table.occupation_lease().unwrap();
    assert!(matches!(lease.expiry, LeaseExpiry::WorkTurnEnd { .. }));
    for fault in [
        "expired lease",
        "renewed lease",
        "inactive Robber",
        "inactive Jack",
    ] {
        let mut stale = pending.clone();
        // Administrative invalidation starts from the actual paid copy's pending receipt.
        match fault {
            "expired lease" => {
                assert_eq!(
                    stale.state.card_table.expire_occupation_lease(lease.expiry),
                    Some(lease)
                );
            }
            "renewed lease" => {
                let replacement = OccupationLease {
                    source: BorrowedRuleSource {
                        event_id: stale.allocate_id().unwrap(),
                        ..lease.source
                    },
                    ..lease
                };
                stale
                    .state
                    .card_table
                    .install_occupation_lease(replacement)
                    .unwrap();
            }
            _ => {
                let physical = if fault == "inactive Robber" {
                    lease.source.copied
                } else {
                    lease.source.jack
                };
                let cause = stale.allocate_id().unwrap();
                stale
                    .state
                    .card_table
                    .deactivate_occupation(
                        physical.owner,
                        physical.card,
                        physical.activation_event_id,
                        cause,
                    )
                    .unwrap();
            }
        }
        assert!(!stale.state.card_table.rule_source_live(lease.rule_source()));
        reject_pending_reward(&mut stale, fault);
    }
}

#[test]
fn cz_robber_focused_borrowed_reward_rejects_wrong_operation_round_usage_actor_and_good() {
    let (pending, proof) = skip_waiting_for_reward(normal_paid_borrowed_robber());
    let skip = pending.state.lifecycle_trace[proof].operation.clone();
    let receive = pending
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .clone();
    for fault in [
        "wrong receipt parent",
        "wrong skip claim",
        "wrong skip target",
        "wrong skip round",
        "wrong usage parent",
        "missing source usage",
        "wrong reward actor",
        "wrong reward good",
        "outside Work phase",
    ] {
        let mut stale = pending.clone();
        // These corruptions retain the real pending reward and its otherwise successful skip.
        match fault {
            "wrong receipt parent" => {
                stale
                    .state
                    .lifecycle
                    .front_mut()
                    .unwrap()
                    .event
                    .operation
                    .parent_event_id = skip.parent_event_id;
            }
            "wrong skip claim" => {
                let rounds::LifecycleEffect::ReceiveWorkTurnSkip { skip_event_id, .. } =
                    &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                *skip_event_id = skip.parent_event_id.unwrap();
            }
            "wrong skip target" => {
                stale.state.lifecycle_trace[proof].operation.target = "work-turn".into()
            }
            "wrong skip round" => stale.state.lifecycle_trace[proof].round -= 1,
            "wrong usage parent" => {
                stale.state.lifecycle_trace[proof].operation.parent_event_id =
                    Some(receive.event_id)
            }
            "missing source usage" => stale.state.source_ability_uses.clear(),
            "wrong reward actor" => {
                let rounds::LifecycleEffect::ReceiveWorkTurnSkip { player, .. } =
                    &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                *player = 1;
            }
            "wrong reward good" => {
                let rounds::LifecycleEffect::ReceiveWorkTurnSkip { good, .. } =
                    &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                *good = Good::Stone;
            }
            _ => stale.state.lifecycle.front_mut().unwrap().phase = Phase::Replenish,
        }
        reject_pending_reward(&mut stale, fault);
    }
}

#[test]
fn cz_robber_focused_borrowed_reward_rejects_a_second_award_before_lease_expiry() {
    let (mut game, _) = skip_waiting_for_reward(normal_paid_borrowed_robber());
    let receipt = game.state.lifecycle.front().unwrap().clone();
    let source = source(&game);
    let food = amount(&game, Good::Food);
    advance_saved_retry(&mut game, "first-copied-reward-body");
    assert_eq!(amount(&game, Good::Food), food + 1);
    assert!(game.state.card_table.rule_source_live(source));
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && event.operation == receipt.event.operation
                    && matches!(
                        event.result,
                        Some(rounds::LifecycleResult::WorkTurnSkipReceipt { .. })
                    )
            })
            .count(),
        1
    );
    // Replay the actual completed Body while its original lease is still live.
    game.state.lifecycle.push_front(receipt);
    reject_pending_reward(&mut game, "the actual reward Body was already successful");
}

#[test]
fn cz_robber_actual_skip_keeps_people_and_action_facts_and_hands_off_once() {
    let mut game = fixture();
    let people = game.state.players[0].workers.clone();
    let trace = game.state.trace.clone();
    let food = amount(&game, Good::Food);
    let command = skip(&game, Good::Food);
    let json = serde_json::to_value(&command).unwrap();
    assert_eq!(json["type"], "skip_work_turn");
    assert_eq!(serde_json::from_value::<Command>(json).unwrap(), command);
    apply(&mut game, command);
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.players[0].workers, people);
    assert_eq!(
        game.state.trace, trace,
        "skip is neither WorkerPlace nor ActionUse"
    );
    assert_eq!(amount(&game, Good::Food), food + 1);
    let successful: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::WorkTurnSkipped { .. })
                )
        })
        .collect();
    assert_eq!(successful.len(), 1);
    assert_eq!(successful[0].actor, Some(0));
    assert!(matches!(successful[0].result,
        Some(rounds::LifecycleResult::WorkTurnSkipped { source: actual, good: Good::Food }) if actual == source(&game)));
}

#[test]
fn cz_robber_skip_is_once_per_round_saved_retryable_and_undoable() {
    let mut game = fixture();
    let before = game.state.clone();
    let command = skip(&game, Good::Wood);
    let receipt = game.apply("skip-retry", command.clone()).unwrap();
    assert_eq!(game.apply("skip-retry", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    let completed = game.clone();
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    game = completed;
    until(&mut game, |g| ready(g, 1, 0));
    assert!(game.skip_work_turn_choices(0).is_empty());
    let retry = skip(&game, Good::Food);
    reject(&mut game, retry);
    until(&mut game, |g| ready(g, 2, 0));
    assert_eq!(game.skip_work_turn_choices(0).len(), 2);
    let command = skip(&game, Good::Food);
    apply(&mut game, command);
    finish(&mut game);
    let rounds: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| {
            (event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::WorkTurnSkipped { .. })
                ))
            .then_some(event.round)
        })
        .collect();
    assert_eq!(rounds, vec![1, 2]);
}

#[test]
fn cz_robber_rejects_wrong_actor_source_reward_and_timing_before_selection() {
    let base = fixture();
    let live = source(&base);
    let mut wrong_event = live;
    wrong_event = crate::occupation_sources::RuleSource::Physical {
        source: crate::occupation_sources::PhysicalRuleSource {
            activation_event_id: wrong_event.activation_event_id() + 10_000,
            ..wrong_event.physical()
        },
    };
    let mut wrong_owner = live;
    wrong_owner = crate::occupation_sources::RuleSource::Physical {
        source: crate::occupation_sources::PhysicalRuleSource {
            owner: 1,
            ..wrong_owner.physical()
        },
    };
    let mut wrong_card = live;
    wrong_card = crate::occupation_sources::RuleSource::Physical {
        source: crate::occupation_sources::PhysicalRuleSource {
            card: CardId::Academic,
            ..wrong_card.physical()
        },
    };
    for (player, source, good) in [
        (1, live, Good::Food),
        (PLAYER_COUNT, live, Good::Food),
        (0, wrong_event, Good::Food),
        (0, wrong_owner, Good::Food),
        (0, wrong_card, Good::Food),
        (0, live, Good::Stone),
    ] {
        let mut game = base.clone();
        reject(
            &mut game,
            Command::SkipWorkTurn {
                player,
                source,
                good,
            },
        );
    }
    let mut game = base.clone();
    game.state.current_player = Some(1);
    assert!(game.skip_work_turn_choices(0).is_empty());
    reject(&mut game, skip(&base, Good::Wood));
    let mut game = base.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    assert!(game.skip_work_turn_choices(0).is_empty());
    reject(&mut game, skip(&base, Good::Food));
    let mut game = base.clone();
    game.state.phase = Phase::Harvest;
    assert!(game.skip_work_turn_choices(0).is_empty());
    reject(&mut game, skip(&base, Good::Food));
}

#[test]
fn cz_robber_source_must_remain_active_even_when_still_owned() {
    let mut game = fixture();
    let live = source(&game);
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, CardId::Robber, live.activation_event_id(), cause)
        .unwrap();
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Robber)
    );
    assert!(game.skip_work_turn_choices(0).is_empty());
    reject(
        &mut game,
        Command::SkipWorkTurn {
            player: 0,
            source: live,
            good: Good::Food,
        },
    );

    let mut queued = fixture();
    let command = skip(&queued, Good::Wood);
    apply(&mut queued, command);
    body(&mut queued);
    let cause = queued.allocate_id().unwrap();
    let activation = source(&queued).activation_event_id();
    queued
        .state
        .card_table
        .deactivate_occupation(0, CardId::Robber, activation, cause)
        .unwrap();
    reject(&mut queued, Command::Advance);
}

#[test]
fn cz_robber_actual_snitch_deactivation_removes_the_still_owned_skip_source() {
    let mut game = fixture();
    game.state.card_table = CardTable::new([
        vec![CardId::Robber, CardId::Snitch],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::Robber);
    let live = source(&game);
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
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Snitch,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Snitch)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Snitch)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::DeactivateOccupation {
                card: CardId::Robber,
                goods: goods(&[(Good::Food, 5)]),
            },
        },
    );
    finish(&mut game);
    until(&mut game, |g| ready(g, 1, 0));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Robber)
    );
    assert!(!game.state.card_table.effect_is_active(CardId::Robber));
    assert!(game.skip_work_turn_choices(0).is_empty());
    reject(
        &mut game,
        Command::SkipWorkTurn {
            player: 0,
            source: live,
            good: Good::Food,
        },
    );
}

#[test]
fn cz_robber_body_rechecks_source_actor_reward_people_and_round_use_atomically() {
    let mut queued = fixture();
    let command = skip(&queued, Good::Food);
    apply(&mut queued, command);
    body(&mut queued);
    let mut completed = fixture();
    let command = skip(&completed, Good::Wood);
    apply(&mut completed, command);
    finish(&mut completed);
    let used = completed
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::WorkTurnSkipped { .. })
                )
        })
        .unwrap()
        .clone();
    for fault in 0..8 {
        let mut stale = queued.clone();
        match fault {
            0 => stale.state.current_player = Some(1),
            1 => stale.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap(),
            2 => {
                for other in 1..PLAYER_COUNT {
                    stale.state.players[other]
                        .workers
                        .fill(Some("forest".into()));
                }
            }
            3 => stale.state.players[0].workers.fill(Some("forest".into())),
            4 => {
                stale.state.lifecycle_trace.push(used.clone());
                stale.state.source_ability_uses = completed.state.source_ability_uses.clone();
            }
            5..=7 => {
                let rounds::LifecycleEffect::SkipWorkTurn {
                    player,
                    source,
                    good,
                } = &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                match fault {
                    5 => *player = 1,
                    6 => {
                        *source = crate::occupation_sources::RuleSource::Physical {
                            source: crate::occupation_sources::PhysicalRuleSource {
                                activation_event_id: source.activation_event_id() + 10_000,
                                ..source.physical()
                            },
                        }
                    }
                    _ => *good = Good::Stone,
                }
            }
            _ => unreachable!(),
        }
        reject(&mut stale, Command::Advance);
    }
}

#[test]
fn cz_robber_opponent_person_qualification_precedes_guest_placement_order() {
    let mut game = fixture();
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some("forest".into()));
    }
    assert!(game.skip_work_turn_choices(0).is_empty());
    game.state.players[1].guest_workers.push(GuestWorker {
        timing: GuestPlacementTiming::AfterOrdinaryPeople,
        use_decision: GuestUseDecision::Accepted,
        round: 1,
        space: None,
    });
    assert_eq!(
        game.guest_availability(1, 0).unwrap(),
        WorkerAvailability::WaitingForEarlierPeople
    );
    assert_eq!(game.skip_work_turn_choices(0).len(), 2);
    for (round, decision) in [
        (0, GuestUseDecision::Accepted),
        (1, GuestUseDecision::Declined),
    ] {
        let mut unavailable = game.clone();
        unavailable.state.players[1].guest_workers[0].round = round;
        unavailable.state.players[1].guest_workers[0].use_decision = decision;
        assert!(unavailable.skip_work_turn_choices(0).is_empty());
        let command = skip(&unavailable, Good::Wood);
        reject(&mut unavailable, command);
    }
    game.state.players[1].guest_workers[0].use_decision = GuestUseDecision::Undecided;
    assert_eq!(game.skip_work_turn_choices(0).len(), 2);
    game.state.players[1].guest_workers.clear();
    game.state.players[1].workers[0] = None;
    game.state.players[1].newborns.insert(0);
    assert!(game.skip_work_turn_choices(0).is_empty());
    game.state.players[1].newborns.clear();
    assert_eq!(game.skip_work_turn_choices(0).len(), 2);
}

#[test]
fn cz_robber_future_room_resident_is_not_a_remaining_person() {
    let mut game = fixture();
    game.state.card_table = CardTable::new([
        vec![CardId::Robber],
        vec![CardId::GuestWorker],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::Robber);
    let cell = game.state.players[1].farm.legal_room_cells()[0];
    game.state.players[1].farm = game.state.players[1]
        .farm
        .plan(crate::farm::FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap()
        .0;
    let event = activate(&mut game, 1, CardId::GuestWorker);
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some("forest".into()));
    }
    game.state.players[1].guest_workers.push(GuestWorker {
        timing: GuestPlacementTiming::RoomResident {
            activation_event_id: event,
        },
        use_decision: GuestUseDecision::Accepted,
        round: 2,
        space: None,
    });
    assert!(game.skip_work_turn_choices(0).is_empty());
    game.state.players[1].guest_workers[0].round = 1;
    assert_eq!(game.skip_work_turn_choices(0).len(), 2);
}

#[test]
fn cz_robber_wood_is_a_card_receipt_for_resource_seller_and_not_an_action_take() {
    let mut game = fixture_with(
        &[
            CardId::ResourceSeller,
            CardId::Woodcutter,
            CardId::BerryPicker,
        ],
        &[],
    );
    let trace = game.state.trace.clone();
    let wood = amount(&game, Good::Wood);
    let food = amount(&game, Good::Food);
    let command = skip(&game, Good::Wood);
    apply(&mut game, command);
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::ResourceSeller)
        })
    });
    let timing = game.timing_observation().unwrap();
    let seller = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::ResourceSeller)
        .unwrap();
    assert_eq!(timing.player, 0);
    assert_eq!(
        game.state.current_player,
        Some(0),
        "receipt responses precede handoff"
    );
    assert!(
        !timing
            .choices
            .iter()
            .any(|choice| matches!(choice.source_card, CardId::Woodcutter | CardId::BerryPicker))
    );
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: seller.key,
            option: EffectOption::Receive {
                goods: goods(&[(Good::Wood, 1)]),
            },
        },
    );
    finish(&mut game);
    assert_eq!(amount(&game, Good::Wood), wood + 2);
    assert_eq!(amount(&game, Good::Food), food);
    assert_eq!(game.state.trace, trace);
    assert_eq!(game.state.current_player, Some(1));
    let activation = game
        .state
        .card_table
        .activation(CardId::ResourceSeller)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
}

#[test]
fn cz_robber_skip_never_becomes_a_lasso_or_waltzer_pair_origin() {
    for pair in [CardId::Lasso, CardId::Waltzer] {
        let mut game = fixture_with(&[pair, CardId::FamilySingers], &[]);
        let trace = game.state.trace.clone();
        let people = game.state.players[0].workers.clone();
        let command = skip(&game, Good::Food);
        apply(&mut game, command);
        until(&mut game, |g| {
            g.state.lifecycle.front().is_some_and(|step| {
                matches!(
                    step.effect,
                    rounds::LifecycleEffect::EndSkippedWorkTurn { .. }
                )
            })
        });
        assert!(
            game.person_pair_origin().is_none(),
            "{pair:?}: skipped turn is not a card placement"
        );
        assert!(!game.legal_actions().iter().any(|command| matches!(
            command,
            Command::Place { player: 0, .. } | Command::PlacePersonOnCard { player: 0, .. }
        )));
        finish(&mut game);
        assert_eq!(game.state.current_player, Some(1));
        assert_eq!(game.state.players[0].workers, people);
        assert_eq!(game.state.trace, trace);
        assert!(
            game.state.players[0]
                .people()
                .into_iter()
                .all(|person| game.person_on_card(0, person).is_none())
        );
    }
}

#[test]
fn cz_robber_paid_taster_turn_is_consumed_without_consuming_a_person() {
    let mut game = fixture_with_starting_player(&[CardId::Taster], &[], 1);
    game.state.players[0].inventory.insert(Good::Food, 20);
    until(&mut game, |g| {
        g.state.round == 2
            && g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Taster)
            })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Taster)
        .unwrap()
        .key;
    assert_eq!(game.state.round_starting_player, 1);
    let food = amount(&game, Good::Food);
    let recipient_food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| ready(g, 2, 0));
    assert_eq!(amount(&game, Good::Food), food - 1);
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        Some(&(recipient_food + 1))
    );
    assert_eq!(game.early_work_turn_player(), Some(0));
    let people = game.state.players[0].workers.clone();
    let trace = game.state.trace.clone();
    let command = skip(&game, Good::Food);
    apply(&mut game, command);
    finish(&mut game);
    assert!(game.state.round_context.early_work_turns.is_empty());
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.players[0].workers, people);
    assert_eq!(game.state.trace, trace);
    assert!(game.skip_work_turn_choices(0).is_empty());
}

#[test]
fn cz_robber_coffee_visitor_skip_hands_off_to_the_paid_taster_before_ordinary_turns() {
    let mut game = fixture_with(&[CardId::CoffeeHouse, CardId::Lasso], &[CardId::Taster]);
    game.state.players[1].inventory.insert(Good::Food, 20);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "coffee_house".into(),
        },
    );
    finish(&mut game);
    until(&mut game, |g| {
        g.state.round == 2
            && g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Taster)
            })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Taster)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 1, key });
    until(&mut game, |g| ready(g, 2, 0));
    assert_eq!(game.coffee_priority_player(), Some(0));
    assert_eq!(game.state.round_context.early_work_turns.len(), 2);
    let people = game.state.players[0].workers.clone();
    let trace = game.state.trace.clone();
    let command = skip(&game, Good::Wood);
    apply(&mut game, command);
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.early_work_turn_player(), Some(1));
    assert_eq!(game.state.round_context.early_work_turns.len(), 1);
    assert_eq!(game.state.players[0].workers, people);
    assert_eq!(game.state.trace, trace);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(0));
    assert!(game.state.round_context.early_work_turns.is_empty());
    assert!(game.skip_work_turn_choices(0).is_empty());
}

#[test]
fn cz_robber_normal_e_cz_deal_save_retry_undo_and_public_record() {
    let owner = 0;
    let mut game = (0..500)
        .map(|seed| Game::with_decks(seed, owner, vec![cards::Deck::E, cards::Deck::Cz]).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(owner)
                .unwrap()
                .contains(&CardId::Robber)
        })
        .expect("bounded real E+Cz deal contains Robber");
    apply(
        &mut game,
        Command::Place {
            player: owner,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: owner,
            card: CardId::Robber,
            cost: cards::CostChoice::Resources,
        },
    );
    finish(&mut game);
    until(&mut game, |g| ready(g, 1, owner));
    let before = game.state.clone();
    let command = game
        .skip_work_turn_choices(owner)
        .into_iter()
        .next()
        .unwrap();
    let receipt = game.apply("normal-robber-skip", command.clone()).unwrap();
    assert_eq!(game.apply("normal-robber-skip", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_public_replay(&game);
    assert_eq!(
        game.state.players[owner].workers,
        before.players[owner].workers
    );
    assert_eq!(game.state.trace, before.trace);
    apply(&mut game, Command::Undo { player: owner });
    assert_eq!(game.state, before);
}

#[test]
fn pi_sunrise_herder_pays_for_cattle_and_settles_housing_before_the_next_turn() {
    let mut game = fixture_with(&[CardId::SunriseHerder], &[]);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::SunriseHerder)
        .unwrap();
    let reward = |good| Command::SkipWorkTurn {
        player: 0,
        source,
        good,
    };
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    let choices = game.skip_work_turn_choices(0);
    for good in [Good::Sheep, Good::Boar, Good::Cattle] {
        assert!(choices.contains(&reward(good)));
    }
    assert!(choices.contains(&skip(&game, Good::Wood)));
    let mut ineligible = game.clone();
    ineligible.state.players[4]
        .workers
        .fill(Some("forest".into()));
    assert!(
        !ineligible
            .skip_work_turn_choices(0)
            .contains(&reward(Good::Sheep))
    );
    assert!(
        ineligible
            .skip_work_turn_choices(0)
            .contains(&skip(&ineligible, Good::Wood))
    );
    let mut already_placed = game.clone();
    apply(
        &mut already_placed,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    finish(&mut already_placed);
    already_placed.state.current_player = Some(0);
    assert!(
        !already_placed
            .skip_work_turn_choices(0)
            .contains(&reward(Good::Sheep))
    );
    let mut unpaid = game.clone();
    unpaid.state.players[0].inventory.clear();
    assert!(
        unpaid
            .skip_work_turn_choices(0)
            .contains(&reward(Good::Boar))
    );
    assert!(
        !unpaid
            .skip_work_turn_choices(0)
            .contains(&reward(Good::Cattle))
    );
    reject(&mut unpaid, reward(Good::Cattle));

    let workers = game.state.players[0].workers.clone();
    apply(&mut game, reward(Good::Cattle));
    until(&mut game, |g| g.state.players[0].housing_pending);
    assert_eq!(game.state.current_player, Some(0));
    assert_eq!(amount(&game, Good::Food), 0);
    assert_eq!(amount(&game, Good::Cattle), 1);
    game = serde_json::from_slice(&serde_json::to_vec(&game).unwrap()).unwrap();
    finish(&mut game);
    assert!(!game.state.players[0].housing_pending);
    assert_eq!(amount(&game, Good::Cattle), 1);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.players[0].workers, workers);
    assert!(!game.placed_family_this_round(0));
    game.state.current_player = Some(0);
    assert!(!game.skip_work_turn_choices(0).contains(&reward(Good::Boar)));
    assert!(
        game.skip_work_turn_choices(0)
            .contains(&skip(&game, Good::Wood))
    );
}
