use super::*;
use crate::rounds::LifecycleResult;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("therapist-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn progress(game: &mut Game) {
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
    } else if let Some(feeding) = game.feeding_observation() {
        Command::Feed {
            player: feeding.player,
            food: feeding.required.min(feeding.available_food),
        }
    } else {
        game.recommend().unwrap_or(Command::Advance)
    };
    apply(game, command);
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if stop(game) {
            return;
        }
        progress(game);
    }
    panic!("Therapist interaction did not reach its expected boundary");
}

fn settled(game: &Game) -> bool {
    // Phase is lookahead; it cannot prove that the actual timing windows drained.
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.timing_observation().is_none()
}

fn lifecycle_bodies(game: &Game) -> impl Iterator<Item = &crate::rounds::LifecycleEvent> {
    // After observations copy the Body result, so counting both duplicates execution.
    game.state
        .lifecycle_trace
        .iter()
        .filter(|entry| entry.boundary.is_none())
}

fn action_choice(game: &Game, player: usize) -> bool {
    game.state.lifecycle.is_empty()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == player && pending.stage == Stage::ActionChoice)
}

fn fixture(hands: [Vec<CardId>; PLAYER_COUNT], owned: &[(usize, CardId)]) -> Game {
    let mut game = Game::new(105_003, 0).unwrap();
    drive(&mut game, settled);
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 30),
            (Good::Wood, 30),
            (Good::Clay, 30),
            (Good::Reed, 30),
            (Good::Stone, 30),
        ]);
    }
    for &(player, card) in owned {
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
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    game
}

fn choose(player: usize, card: CardId) -> Command {
    Command::ChooseCard {
        player,
        card,
        cost: CostChoice::Resources,
    }
}

fn start(game: &mut Game, player: usize, worker: usize, space: &str, card: CardId) {
    game.state.current_player = Some(player);
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
    drive(game, |game| action_choice(game, player));
    assert!(game.legal_actions().contains(&choose(player, card)));
    apply(game, choose(player, card));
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

fn take_effect(game: &mut Game, card: CardId) {
    drive(game, |game| effect_key(game, card).is_some());
    let (player, key) = effect_key(game, card).unwrap();
    apply(game, Command::ChooseEffect { player, key });
}

fn replace(game: &mut Game, player: usize, selected: CardId) -> u64 {
    take_effect(game, CardId::Therapist);
    drive(game, |game| game.occupation_replacement_waiting().is_some());
    let (actor, source, original) = game.occupation_replacement_waiting().unwrap();
    assert_eq!(actor, player);
    assert_ne!(original, selected);
    let event = source.trigger_event_id;
    assert!(game.legal_actions().contains(&choose(player, selected)));
    apply(game, choose(player, selected));
    event
}

fn food(game: &Game, player: usize) -> u32 {
    game.state.players[player]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0)
}

fn bodies(game: &Game, player: usize) -> Vec<(u64, CardId, Inventory, u32)> {
    game.state
        .trace
        .iter()
        .filter(|entry| entry.actor == player && entry.stage == Stage::CardBody)
        .map(|entry| {
            let card = entry.card.as_ref().unwrap();
            (
                entry.operation.as_ref().unwrap().event_id,
                card.card,
                card.payment.clone(),
                card.begging,
            )
        })
        .collect()
}

#[test]
fn o_therapist_interaction_lover_replacement_grows_family_and_pays_ski_instructor() {
    let mut game = fixture(
        [
            vec![CardId::Therapist],
            vec![CardId::Woodcutter, CardId::Lover],
            vec![CardId::SkiInstructor],
            vec![],
            vec![],
        ],
        &[(0, CardId::Therapist), (2, CardId::SkiInstructor)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    start(&mut game, 1, 0, "occupation", CardId::Woodcutter);
    let event = replace(&mut game, 1, CardId::Lover);
    drive(&mut game, settled);
    assert_eq!(
        bodies(&game, 1),
        vec![(event, CardId::Lover, goods(&[(Good::Food, 1)]), 3)]
    );
    assert_eq!(game.state.players[1].workers.len(), 3);
    assert_eq!(game.state.players[1].begging, 4);
    assert_eq!(food(&game, 1), 0);
    assert_eq!(food(&game, 2), 1);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Lover)
    );
}

#[test]
fn o_therapist_interaction_chief_opens_fixed_daughter_play_without_another_replacement() {
    let mut game = fixture(
        [
            vec![CardId::Therapist],
            vec![CardId::Woodcutter, CardId::Chief],
            vec![CardId::ChiefDaughter, CardId::WellBuilder],
            vec![],
            vec![],
        ],
        &[(0, CardId::Therapist)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    start(&mut game, 1, 0, "occupation", CardId::Woodcutter);
    let event = replace(&mut game, 1, CardId::Chief);
    take_effect(&mut game, CardId::ChiefDaughter);
    drive(&mut game, |game| action_choice(game, 2));
    assert!(
        game.legal_actions()
            .contains(&choose(2, CardId::ChiefDaughter))
    );
    assert!(
        !game
            .legal_actions()
            .contains(&choose(2, CardId::WellBuilder))
    );
    apply(&mut game, choose(2, CardId::ChiefDaughter));
    let daughter_event = game.state.pending.as_ref().unwrap().card_event_id.unwrap();
    for _ in 0..600 {
        assert!(effect_key(&game, CardId::Therapist).is_none());
        if settled(&game) {
            break;
        }
        progress(&mut game);
    }
    assert!(settled(&game));
    assert_eq!(
        bodies(&game, 1),
        vec![(event, CardId::Chief, goods(&[(Good::Food, 1)]), 1)]
    );
    assert_eq!(
        bodies(&game, 2),
        vec![(daughter_event, CardId::ChiefDaughter, Inventory::new(), 0)]
    );
    assert_eq!(food(&game, 0), 1);
    assert_eq!(food(&game, 2), 0);
    assert!(
        game.state
            .card_table
            .hand(2)
            .unwrap()
            .contains(&CardId::WellBuilder)
    );
    assert_eq!(
        lifecycle_bodies(&game)
            .filter(|entry| matches!(
                entry.result,
                Some(LifecycleResult::OccupationReplacement { .. })
            ))
            .count(),
        1
    );
}

#[test]
fn o_therapist_interaction_extra_chief_pays_printed_cost_with_zero_ordinary_fee() {
    let mut game = fixture(
        [
            vec![CardId::Tutor, CardId::Therapist, CardId::Chief],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Tutor)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 5)]);
    start(&mut game, 0, 0, "occupation", CardId::Therapist);
    take_effect(&mut game, CardId::Therapist);
    drive(&mut game, |game| action_choice(game, 0));
    assert_eq!(food(&game, 0), 2);
    apply(&mut game, choose(0, CardId::Chief));
    drive(&mut game, settled);
    let played = bodies(&game, 0);
    assert_eq!(played.len(), 2);
    assert_eq!(
        (played[0].1, &played[0].2, played[0].3),
        (CardId::Therapist, &goods(&[(Good::Food, 1)]), 0)
    );
    assert_eq!(
        (played[1].1, &played[1].2, played[1].3),
        (CardId::Chief, &goods(&[(Good::Food, 2)]), 0)
    );
    assert_ne!(played[0].0, played[1].0);
    assert_eq!(food(&game, 0), 0);
    assert_eq!(game.state.players[0].begging, 0);
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 3);
    assert_eq!(
        game.state.players[0]
            .workers
            .iter()
            .filter(|worker| worker.is_some())
            .count(),
        1
    );
}

#[test]
fn o_therapist_interaction_selected_dance_receipt_and_retained_before_rewards_share_one_play() {
    let mut game = fixture(
        [
            vec![CardId::Therapist],
            vec![
                CardId::Cook,
                CardId::WellBuilder,
                CardId::Patron,
                CardId::Bookshelf,
                CardId::Woodcutter,
                CardId::DanceInstructor,
            ],
            vec![],
            vec![],
            vec![],
        ],
        &[
            (0, CardId::Therapist),
            (1, CardId::Cook),
            (1, CardId::WellBuilder),
            (1, CardId::Patron),
            (1, CardId::Bookshelf),
        ],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    start(&mut game, 1, 0, "occupation", CardId::Woodcutter);
    let event = replace(&mut game, 1, CardId::DanceInstructor);
    drive(&mut game, settled);
    assert_eq!(
        bodies(&game, 1),
        vec![(event, CardId::DanceInstructor, goods(&[(Good::Food, 1)]), 0)]
    );
    assert_eq!(food(&game, 1), 9);
    assert_eq!(game.state.card_table.occupation_count(1).unwrap(), 3);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::DanceInstructor)
    );
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    for card in [CardId::Bookshelf, CardId::Patron] {
        let receipts: Vec<_> = lifecycle_bodies(&game)
            .filter_map(|entry| match &entry.result {
                Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == card => {
                    Some(source)
                }
                _ => None,
            })
            .collect();
        assert_eq!(receipts.len(), 1);
        assert_eq!(receipts[0].trigger_event_id, event);
    }
    let receipts: Vec<_> = lifecycle_bodies(&game)
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::SelfBeforePaymentReceipt {
                source,
                goods: received,
                ..
            }) => Some((source, received)),
            _ => None,
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].0.card_play_event_id, event);
    assert_eq!(receipts[0].1, &goods(&[(Good::Food, 4)]));
}

#[test]
fn o_therapist_interaction_replacing_later_dance_keeps_the_prior_completed_receipt() {
    let mut game = fixture(
        [
            vec![CardId::Therapist],
            vec![CardId::DanceInstructor, CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Therapist)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    start(&mut game, 1, 0, "occupation", CardId::DanceInstructor);
    drive(&mut game, settled);
    assert_eq!(food(&game, 1), 4);
    let first = bodies(&game, 1)[0].0;
    start(
        &mut game,
        1,
        1,
        "p5_occupation_or_family_growth",
        CardId::DanceInstructor,
    );
    let second = replace(&mut game, 1, CardId::Woodcutter);
    drive(&mut game, settled);
    assert_ne!(first, second);
    assert_eq!(
        bodies(&game, 1),
        vec![
            (first, CardId::DanceInstructor, Inventory::new(), 0),
            (second, CardId::Woodcutter, goods(&[(Good::Food, 1)]), 0),
        ]
    );
    assert_eq!(food(&game, 1), 4);
    let receipt_events: Vec<_> = lifecycle_bodies(&game)
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::SelfBeforePaymentReceipt { source, .. }) => {
                Some(source.card_play_event_id)
            }
            _ => None,
        })
        .collect();
    assert_eq!(receipt_events, vec![first]);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::DanceInstructor)
    );
}

#[test]
fn o_therapist_interaction_blocked_student_redraw_keeps_the_original_dance_play() {
    let mut blocked_redraw = fixture(
        [
            vec![CardId::Therapist],
            vec![
                CardId::PerpetualStudent,
                CardId::Cook,
                CardId::DanceInstructor,
                CardId::WellBuilder,
                CardId::Ratcatcher,
            ],
            vec![],
            vec![],
            vec![],
        ],
        &[
            (0, CardId::Therapist),
            (1, CardId::PerpetualStudent),
            (1, CardId::Cook),
        ],
    );
    blocked_redraw.state.round = 10;
    blocked_redraw.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    start(
        &mut blocked_redraw,
        1,
        0,
        "p5_occupation_or_family_growth",
        CardId::DanceInstructor,
    );
    take_effect(&mut blocked_redraw, CardId::Therapist);
    drive(&mut blocked_redraw, |game| {
        game.occupation_replacement_waiting().is_some()
    });
    let event = blocked_redraw
        .state
        .pending
        .as_ref()
        .unwrap()
        .card_event_id
        .unwrap();
    assert_eq!(food(&blocked_redraw, 1), 1);
    assert_eq!(
        blocked_redraw.legal_actions(),
        vec![choose(1, CardId::DanceInstructor)]
    );
    apply(&mut blocked_redraw, choose(1, CardId::DanceInstructor));
    drive(&mut blocked_redraw, settled);
    assert_eq!(
        bodies(&blocked_redraw, 1),
        vec![(event, CardId::DanceInstructor, goods(&[(Good::Food, 2)]), 0)]
    );
    assert_eq!(food(&blocked_redraw, 1), 3);
    assert_eq!(blocked_redraw.state.players[1].begging, 0);
    assert_eq!(
        lifecycle_bodies(&blocked_redraw)
            .filter(|entry| matches!(
                &entry.result,
                Some(LifecycleResult::SelfBeforePaymentReceipt { source, .. })
                    if source.card_play_event_id == event
            ))
            .count(),
        1
    );
}

#[test]
fn o_therapist_interaction_writing_desk_new_play_can_be_replaced_once_again_at_its_own_fee() {
    let mut game = fixture(
        [
            vec![CardId::Therapist],
            vec![
                CardId::Cook,
                CardId::Tanner,
                CardId::WritingDesk,
                CardId::WellBuilder,
                CardId::ClayPlasterer,
                CardId::ReedCollector,
            ],
            vec![],
            vec![],
            vec![],
        ],
        &[
            (0, CardId::Therapist),
            (1, CardId::Cook),
            (1, CardId::Tanner),
            (1, CardId::WritingDesk),
        ],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    game.state.players[1].inventory = goods(&[(Good::Food, 10)]);
    start(&mut game, 1, 0, "occupation", CardId::WellBuilder);
    let first = replace(&mut game, 1, CardId::ClayPlasterer);
    take_effect(&mut game, CardId::WritingDesk);
    drive(&mut game, |game| action_choice(game, 1));
    apply(&mut game, choose(1, CardId::WellBuilder));
    let second = replace(&mut game, 1, CardId::ReedCollector);
    drive(&mut game, settled);
    assert_ne!(first, second);
    assert_eq!(
        bodies(&game, 1),
        vec![
            (first, CardId::ClayPlasterer, goods(&[(Good::Food, 1)]), 0),
            (second, CardId::ReedCollector, goods(&[(Good::Food, 2)]), 0),
        ]
    );
    assert_eq!(food(&game, 0), 0);
    assert_eq!(food(&game, 1), 9);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::WellBuilder)
    );
    let replacement_events: Vec<_> = lifecycle_bodies(&game)
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::OccupationReplacement { source, .. }) => {
                Some(source.trigger_event_id)
            }
            _ => None,
        })
        .collect();
    assert_eq!(replacement_events, vec![first, second]);
}

#[test]
fn o_therapist_interaction_educator_gets_one_grant_for_the_final_occupation() {
    let mut game = fixture(
        [
            vec![CardId::Therapist],
            vec![CardId::Woodcutter, CardId::WellBuilder],
            vec![CardId::Educator, CardId::Cook, CardId::Tanner],
            vec![],
            vec![],
        ],
        &[(0, CardId::Therapist), (2, CardId::Educator)],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    game.state.players[2].inventory = goods(&[(Good::Food, 6)]);
    start(&mut game, 1, 0, "occupation", CardId::Woodcutter);
    let event = replace(&mut game, 1, CardId::WellBuilder);
    take_effect(&mut game, CardId::Educator);
    drive(&mut game, |game| action_choice(game, 2));
    apply(&mut game, choose(2, CardId::Cook));
    for _ in 0..600 {
        assert!(effect_key(&game, CardId::Educator).is_none());
        if settled(&game) {
            break;
        }
        progress(&mut game);
    }
    assert!(settled(&game));
    assert_eq!(
        bodies(&game, 1),
        vec![(event, CardId::WellBuilder, Inventory::new(), 0)]
    );
    let educator_play = bodies(&game, 2);
    assert_eq!(educator_play.len(), 1);
    assert_eq!(
        (educator_play[0].1, &educator_play[0].2),
        (CardId::Cook, &goods(&[(Good::Food, 3)]))
    );
    assert_eq!(food(&game, 2), 3);
    assert_eq!(game.state.card_table.occupation_count(2).unwrap(), 2);
}
