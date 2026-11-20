use super::*;

#[test]
fn o_therapist_printed_definition_executes() {
    let card = cards::card(CardId::try_from(105003).unwrap()).expect("Therapist executes");
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(cards::metadata(card.id).deck, Some(Deck::O));
    assert_eq!(cards::metadata(card.id).min_players, Some(3));
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert!(card.additional_play_cost.is_empty());
}

use crate::rounds::{LifecycleEffect, LifecycleResult};
use crate::rule_actions::TimingEffect;

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("therapist-test-{}", game.ledger.len()), command)
        .unwrap();
}
fn progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|choice| choice.execution == crate::abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                },
            )
    } else {
        game.recommend()
            .expect("real occupation has a continuation")
    };
    apply(game, command);
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..150 {
        if condition(game) {
            return;
        }
        progress(game);
    }
    panic!("occupation did not reach its expected boundary");
}
fn finish(game: &mut Game) {
    until(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}
fn activate(game: &mut Game, player: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            cards::CostChoice::Resources,
            game.card_play_conditions(player, fee),
            game.state.round,
        )
        .unwrap();
    let id = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, id).unwrap();
}
fn fixture(actor: usize, hand: Vec<CardId>, owned: &[CardId], food: u32) -> Game {
    let mut game = Game::new(84, actor).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0].push(CardId::Therapist);
    hands[actor].extend(hand);
    hands[actor].extend_from_slice(owned);
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 20),
            (Good::Wood, 20),
            (Good::Clay, 20),
            (Good::Reed, 20),
            (Good::Stone, 20),
        ]);
    }
    activate(&mut game, 0, CardId::Therapist);
    for &card in owned {
        activate(&mut game, actor, card);
    }
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    game.state.players[actor].inventory = goods(&[(Good::Food, food)]);
    game
}
fn start(game: &mut Game, actor: usize, space: &str, card: Option<CardId>) {
    apply(
        game,
        Command::Place {
            player: actor,
            worker: 0,
            space: space.into(),
        },
    );
    until(game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        game,
        card.map_or(
            Command::ChooseRandomOccupation {
                player: actor,
                cost: cards::CostChoice::Resources,
            },
            |card| Command::ChooseCard {
                player: actor,
                card,
                cost: cards::CostChoice::Resources,
            },
        ),
    );
}
fn offer(game: &mut Game) -> Command {
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| matches!(choice.effect, TimingEffect::ReplaceOccupation))
        })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| matches!(choice.effect, TimingEffect::ReplaceOccupation))
        .unwrap();
    assert_eq!(choice.source_card, CardId::Therapist);
    assert_eq!(
        choice.source_activation_event_id,
        Some(
            game.state
                .card_table
                .activation(CardId::Therapist)
                .unwrap()
                .event_id
        )
    );
    assert_eq!(timing.player, 0);
    Command::ChooseEffect {
        player: timing.player,
        key: choice.key,
    }
}
fn accept(game: &mut Game) {
    let command = offer(game);
    apply(game, command);
    until(game, |game| game.occupation_replacement_waiting().is_some());
}
fn choose(actor: usize, card: CardId) -> Command {
    Command::ChooseCard {
        player: actor,
        card,
        cost: cards::CostChoice::Resources,
    }
}
fn same_occupation_state(actual: &Game, expected: &Game) {
    for player in 0..PLAYER_COUNT {
        assert_eq!(
            actual.state.players[player].inventory,
            expected.state.players[player].inventory
        );
        assert_eq!(
            actual.state.players[player].begging,
            expected.state.players[player].begging
        );
        assert_eq!(
            actual.state.card_table.hand(player).unwrap(),
            expected.state.card_table.hand(player).unwrap()
        );
        assert_eq!(
            actual.state.card_table.owned(player).unwrap(),
            expected.state.card_table.owned(player).unwrap()
        );
    }
    let selected = |game: &Game| {
        game.state.pending.as_ref().map(|pending| {
            (
                pending.stage,
                pending.card_event_id,
                pending.card_play.as_ref().map(PreparedPlay::card),
            )
        })
    };
    assert_eq!(selected(actual), selected(expected));
    assert!(
        actual.state.trace == expected.state.trace,
        "action trace changed"
    );
    assert!(
        actual.state.lifecycle_trace == expected.state.lifecycle_trace,
        "lifecycle trace changed"
    );
    assert_eq!(actual.state.card_random, expected.state.card_random);
    assert!(
        actual.legal_actions() == expected.legal_actions(),
        "legal choices changed"
    );
}
fn final_play(game: &Game, actor: usize, event: u64, card: CardId) {
    let bodies: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.actor == actor && entry.stage == Stage::CardBody)
        .collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0].operation.as_ref().unwrap().event_id, event);
    assert_eq!(bodies[0].card.as_ref().unwrap().card, card);
}
// These source-loss clones keep the actor's physical alternatives intact.
fn lose_therapist(game: &mut Game) {
    let hands = std::array::from_fn(|player| {
        game.state
            .card_table
            .hand(player)
            .unwrap()
            .iter()
            .copied()
            .collect()
    });
    game.state.card_table = CardTable::new(hands).unwrap();
}

#[test]
fn o_therapist_foreign_manual_choice_source_bodies_and_partial_retry_are_atomic() {
    let mut game = fixture(1, vec![CardId::Woodcutter, CardId::WellBuilder], &[], 0);
    start(&mut game, 1, "occupation", Some(CardId::Woodcutter));
    let command = offer(&mut game);
    let event = game.state.pending.as_ref().unwrap().card_event_id.unwrap();
    let Command::ChooseEffect { key, .. } = command else {
        unreachable!()
    };
    let before = game.clone();
    assert!(
        game.apply(
            "foreign-cannot-use-owner-ability",
            Command::ChooseEffect { player: 1, key }
        )
        .is_err()
    );
    same_occupation_state(&game, &before);
    let mut no_food = game.clone();
    no_food.state.players[0].inventory.clear();
    assert!(no_food.timing_observation().is_none_or(|timing| {
        !timing
            .choices
            .iter()
            .any(|choice| matches!(choice.effect, TimingEffect::ReplaceOccupation))
    }));
    let receipt = game
        .apply("therapist-gift-choice", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("therapist-gift-choice", command).unwrap(),
        receipt
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    until(&mut game, |game| {
        matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(LifecycleEffect::BeginOccupationReplacement { .. })
        )
    });
    let mut lost_before_transfer = game.clone();
    lose_therapist(&mut lost_before_transfer);
    let before = lost_before_transfer.clone();
    assert!(
        lost_before_transfer
            .apply("inactive-transfer-source", Command::Advance)
            .is_err()
    );
    same_occupation_state(&lost_before_transfer, &before);
    until(&mut game, |game| {
        game.occupation_replacement_waiting().is_some()
    });
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 1)]));
    assert_eq!(game.occupation_replacement_waiting().unwrap().0, 1);
    for invalid in [
        choose(0, CardId::WellBuilder),
        choose(1, CardId::Woodcutter),
    ] {
        let before = game.clone();
        assert!(game.apply("invalid-replacement", invalid).is_err());
        same_occupation_state(&game, &before);
    }
    let choice = choose(1, CardId::WellBuilder);
    let receipt = game
        .apply("actual-replacement-choice", choice.clone())
        .unwrap();
    assert_eq!(
        game.apply("actual-replacement-choice", choice).unwrap(),
        receipt
    );
    until(&mut game, |game| {
        matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(LifecycleEffect::SelectOccupationReplacement { .. })
        )
    });
    let mut lost_before_select = game.clone();
    lose_therapist(&mut lost_before_select);
    let before = lost_before_select.clone();
    assert!(
        lost_before_select
            .apply("inactive-selection-source", Command::Advance)
            .is_err()
    );
    same_occupation_state(&lost_before_select, &before);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut saved);
    same_occupation_state(&game, &saved);
    final_play(&game, 1, event, CardId::WellBuilder);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert!(
        !game
            .state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert_eq!(game.state.card_table.owned(1).unwrap().len(), 1);
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 1)]));

    let mut one = fixture(1, vec![CardId::Woodcutter], &[], 0);
    start(&mut one, 1, "occupation", Some(CardId::Woodcutter));
    accept(&mut one);
    let event = one.state.pending.as_ref().unwrap().card_event_id.unwrap();
    assert_eq!(one.legal_actions(), vec![choose(1, CardId::Woodcutter)]);
    apply(&mut one, choose(1, CardId::Woodcutter));
    finish(&mut one);
    final_play(&one, 1, event, CardId::Woodcutter);
    assert_eq!(one.state.players[1].inventory, goods(&[(Good::Food, 1)]));

    let mut own = fixture(0, vec![CardId::Woodcutter], &[], 1);
    start(&mut own, 0, "occupation", Some(CardId::Woodcutter));
    until(&mut own, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            matches!(pending.stage, Stage::CardPaymentBefore | Stage::CardBody)
        })
    });
    let event = own.state.pending.as_ref().unwrap().card_event_id.unwrap();
    assert!(!own.can_replace_occupation(0, event));
}

#[test]
fn o_therapist_chief_printed_additional_food_shortfall_is_actual_begging() {
    let mut game = fixture(1, vec![CardId::Woodcutter, CardId::Chief], &[], 0);
    start(&mut game, 1, "occupation", Some(CardId::Woodcutter));
    accept(&mut game);
    let event = game.state.pending.as_ref().unwrap().card_event_id.unwrap();
    assert!(game.legal_actions().contains(&choose(1, CardId::Chief)));
    apply(&mut game, choose(1, CardId::Chief));
    finish(&mut game);
    final_play(&game, 1, event, CardId::Chief);
    assert!(game.state.players[1].inventory.is_empty());
    assert_eq!(game.state.players[1].begging, 1);
    let fact = game
        .state
        .trace
        .iter()
        .find(|entry| entry.stage == Stage::CardPaymentBody && entry.actor == 1)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(fact.payment, goods(&[(Good::Food, 1)]));
    assert_eq!(fact.begging, 1);
}

#[test]
fn o_therapist_student_manual_replacement_cancels_only_the_original_three_food() {
    let mut game = fixture(
        1,
        vec![CardId::Woodcutter, CardId::WellBuilder],
        &[CardId::PerpetualStudent],
        0,
    );
    start(&mut game, 1, "occupation", None);
    accept(&mut game);
    let event = game.state.pending.as_ref().unwrap().card_event_id.unwrap();
    let original = game.occupation_replacement_waiting().unwrap().2;
    let selected = game
        .state
        .card_table
        .hand(1)
        .unwrap()
        .iter()
        .copied()
        .find(|&card| card != original)
        .unwrap();
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 4)]));
    apply(&mut game, choose(1, selected));
    finish(&mut game);
    final_play(&game, 1, event, selected);
    assert!(game.state.players[1].inventory.is_empty());
    assert_eq!(game.state.players[1].begging, 0);
    assert!(game.state.card_table.hand(1).unwrap().contains(&original));
    assert!(game.state.lifecycle_trace.iter().any(|entry|matches!(entry.result,Some(LifecycleResult::OccupationReplacement {original:prior,selected:final_card,random:false,cancelled_student_food:3,..}) if prior==original && final_card==selected)));
    assert_eq!(student_receipts(&game), 1);
}
fn student_receipts(game: &Game) -> usize {
    game.state
        .lifecycle_trace
        .iter()
        .filter(|entry| {
            entry.boundary.is_none()
                && matches!(
                    entry.result,
                    Some(LifecycleResult::ImmediateCardReceipt {
                        card: CardId::PerpetualStudent,
                        ..
                    })
                )
        })
        .count()
}
#[test]
fn o_therapist_student_redraw_is_required_when_manual_fee_is_unaffordable() {
    let mut game = fixture(
        1,
        vec![CardId::Woodcutter, CardId::WellBuilder],
        &[CardId::PerpetualStudent, CardId::Cook],
        0,
    );
    start(&mut game, 1, "p5_occupation_or_family_growth", None);
    accept(&mut game);
    let event = game.state.pending.as_ref().unwrap().card_event_id.unwrap();
    let original = game.occupation_replacement_waiting().unwrap().2;
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 4)]));
    assert_eq!(
        game.legal_actions(),
        vec![Command::ChooseRandomOccupation {
            player: 1,
            cost: cards::CostChoice::Resources
        }]
    );
    let before = game.clone();
    let alternative = game
        .state
        .card_table
        .hand(1)
        .unwrap()
        .iter()
        .copied()
        .find(|&card| card != original)
        .unwrap();
    assert!(
        game.apply("ordinary-fee-cannot-be-begged", choose(1, alternative))
            .is_err()
    );
    same_occupation_state(&game, &before);
    apply(
        &mut game,
        Command::ChooseRandomOccupation {
            player: 1,
            cost: cards::CostChoice::Resources,
        },
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut saved);
    same_occupation_state(&game, &saved);
    final_play(&game, 1, event, alternative);
    assert!(game.state.card_table.hand(1).unwrap().contains(&original));
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 2)]));
    assert_eq!(game.state.players[1].begging, 0);
    assert_eq!(student_receipts(&game), 1);
    assert!(game.state.lifecycle_trace.iter().any(|entry|matches!(entry.result,Some(LifecycleResult::OccupationReplacement {original:prior,selected,random:true,cancelled_student_food:0,..}) if prior==original && selected!=original)));
}

#[test]
fn o_therapist_bookshelf_and_patron_before_rewards_are_each_retained_once() {
    let mut game = fixture(
        1,
        vec![CardId::ClayPlasterer, CardId::WellBuilder],
        &[
            CardId::Woodcutter,
            CardId::Cook,
            CardId::Patron,
            CardId::Bookshelf,
        ],
        0,
    );
    start(&mut game, 1, "occupation", Some(CardId::ClayPlasterer));
    accept(&mut game);
    let event = game.state.pending.as_ref().unwrap().card_event_id.unwrap();
    apply(&mut game, choose(1, CardId::WellBuilder));
    finish(&mut game);
    final_play(&game, 1, event, CardId::WellBuilder);
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 5)]));
    assert_eq!(game.state.players[1].begging, 0);
    for (card, amount) in [(CardId::Bookshelf, 3), (CardId::Patron, 2)] {
        let receipts: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter_map(|entry| match &entry.result {
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if entry.boundary.is_none() && source.card() == card =>
                {
                    Some((source, goods))
                }
                _ => None,
            })
            .collect();
        assert_eq!(receipts.len(), 1);
        assert_eq!(receipts[0].0.trigger_event_id, event);
        assert_eq!(*receipts[0].1, goods(&[(Good::Food, amount)]));
    }
}

#[test]
fn o_therapist_on_play_two_food_opens_one_free_extra_occupation() {
    let mut game = Game::new(12, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Therapist, CardId::Cook],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    start(&mut game, 0, "occupation", Some(CardId::Therapist));
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Therapist))
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::Therapist)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| {
        g.legal_actions().contains(&choose(0, CardId::Cook))
    });
    assert!(game.state.players[0].inventory.is_empty());
    apply(&mut game, choose(0, CardId::Cook));
    finish(&mut game);
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    assert_eq!(
        game.state.players[0]
            .workers
            .iter()
            .filter(|w| w.is_some())
            .count(),
        1
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|e| e.stage == Stage::CardBody && e.actor == 0)
            .count(),
        2
    );
    assert!(game.state.lifecycle_trace.iter().all(|e| !matches!(
        e.result,
        Some(LifecycleResult::OccupationReplacement { .. })
    )));
}

#[test]
fn o_therapist_normal_e_o_foreign_replacement_save_retry_undo_barrier_record() {
    let mut game = Game::with_decks(0, 0, vec![Deck::E, Deck::O]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Therapist)
    );
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::MasterBrewer)
    );
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Mason)
    );
    let initial = game.clone();
    start(&mut game, 0, "occupation", Some(CardId::Therapist));
    finish(&mut game);
    let mut undo = game.clone();
    apply(&mut undo, Command::Undo { player: 0 });
    same_occupation_state(&undo, &initial);
    assert_eq!(
        undo.state.players[0].workers,
        initial.state.players[0].workers
    );
    assert_eq!(undo.record(), initial.record());
    start(
        &mut game,
        1,
        "p5_occupation_or_family_growth",
        Some(CardId::MasterBrewer),
    );
    accept(&mut game);
    let event = game.state.pending.as_ref().unwrap().card_event_id.unwrap();
    assert_eq!(game.decision_player(), Some(1));
    assert!(
        game.legal_actions_for(0)
            .unwrap()
            .iter()
            .all(|c| !matches!(c, Command::ChooseCard { .. }))
    );
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|c| matches!(c, Command::Undo { .. }))
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = choose(1, CardId::Mason);
    let transition = game
        .apply("normal-therapist-replacement", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("normal-therapist-replacement", command.clone())
            .unwrap(),
        transition
    );
    restored
        .apply("normal-therapist-replacement", command)
        .unwrap();
    finish(&mut game);
    finish(&mut restored);
    same_occupation_state(&game, &restored);
    final_play(&game, 1, event, CardId::Mason);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::MasterBrewer)
    );
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 3)]));
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    same_occupation_state(replay.game(), &game);
    assert_eq!(replay.record(), record);
}

#[test]
fn o_therapist_replaces_only_the_original_deferred_self_receipt() {
    let mut game = fixture(1, vec![CardId::DanceInstructor, CardId::Woodcutter], &[], 0);
    start(&mut game, 1, "occupation", Some(CardId::DanceInstructor));
    accept(&mut game);
    let event = game.state.pending.as_ref().unwrap().card_event_id.unwrap();
    apply(&mut game, choose(1, CardId::Woodcutter));
    finish(&mut game);
    final_play(&game, 1, event, CardId::Woodcutter);
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 1)]));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::DanceInstructor)
    );
    assert!(game.state.lifecycle_trace.iter().all(|e| !matches!(&e.result, Some(LifecycleResult::SelfBeforePaymentReceipt { source, .. }) if source.card_play_event_id == event)));
}
