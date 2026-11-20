//! Focused classic Clay Digger and Juggler contracts.
use super::*;

#[test]
fn i_take_cards_have_complete_classic_definitions() {
    for numeric in [101230, 101237] {
        let id = CardId::try_from(numeric).unwrap();
        let definition = cards::card(id).expect("implemented classic occupation");
        assert_eq!(definition.kind, cards::CardKind::Occupation);
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(cards::metadata(id).min_players, Some(4));
        assert!(CardId::IMPLEMENTED.contains(&id));
    }
}

fn fixture(hands: [Vec<CardId>; PLAYER_COUNT], food: u32, space: &str) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new(hands.clone()).unwrap();
    for (owner, cards) in hands.iter().enumerate() {
        for &card in cards {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    owner,
                    card,
                    &goods(&[(Good::Food, 100), (Good::Wood, 100), (Good::Clay, 100)]),
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
            game.create_card_action_space(owner, card, event).unwrap();
        }
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    if !game.state.spaces.iter().any(|s| s.id == space) {
        game.state.spaces.push(crate::space(
            space,
            "Gather food",
            &[(Good::Food, 1)],
            &[],
            ImplementationStatus::Supported,
        ));
    }
    if space != "clay_digger" {
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == space)
            .unwrap()
            .accumulation = goods(&[(Good::Food, food)]);
    }
    game
}
fn step(game: &mut Game, command: Command) {
    let id = format!("take-test-{}", game.ledger.len());
    game.apply(&id, command).unwrap();
}
pub(super) fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..250 {
        if stop(game) {
            return;
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::FinishTiming { .. }))
            .or_else(|| game.recommend())
            .expect("action continues");
        step(game, command);
    }
    panic!("action did not reach boundary");
}
fn begin(game: &mut Game, space: &str) {
    step(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        },
    );
    if space == "p5_build_room_or_traveling_players" {
        drive(game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        step(game, Command::ChooseTravelingPlayers { player: 0 });
    }
}
fn choose(game: &mut Game, card: CardId) {
    drive(game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == card))
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == card)
        .unwrap()
        .key;
    step(
        game,
        Command::ChooseEffect {
            player: timing.player,
            key,
        },
    );
}
pub(super) fn finish(game: &mut Game) {
    drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}

#[test]
fn i_take_cards_clay_digger_initial_refill_fee_and_owner_exemption() {
    let mut game = fixture(
        [vec![CardId::ClayDigger], vec![], vec![], vec![], vec![]],
        0,
        "clay_digger",
    );
    let find = |g: &Game| {
        g.state
            .spaces
            .iter()
            .find(|s| s.id == "clay_digger")
            .unwrap()
            .clone()
    };
    assert_eq!(find(&game).accumulation, goods(&[(Good::Clay, 3)]));
    assert_eq!(find(&game).refill, goods(&[(Good::Clay, 1)]));
    let activation = game
        .state
        .card_table
        .activation(CardId::ClayDigger)
        .unwrap()
        .event_id;
    game.create_card_action_space(0, CardId::ClayDigger, activation)
        .unwrap();
    assert_eq!(find(&game).accumulation, goods(&[(Good::Clay, 3)]));
    assert!(game.action_space_fee(0, "clay_digger").unwrap().is_none());
    assert!(matches!(
        game.action_space_fee(1, "clay_digger"),
        Err(RuleError::InsufficientGoods)
    ));
    game.state.players[1].inventory = goods(&[(Good::Food, 3)]);
    let fee = game.action_space_fee(1, "clay_digger").unwrap().unwrap();
    assert_eq!(fee.goods, goods(&[(Good::Food, 3)]));
    game.transfer_action_space_fee(1, &fee).unwrap();
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 3)]));
    assert!(game.state.players[1].inventory.is_empty());
    let operation = game.operation("replenish-phase", None).unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::Replenish,
        2,
        &operation,
        None,
        None,
        rounds::LifecycleEffect::Replenish,
    ));
    step(&mut game, Command::Advance);
    assert_eq!(find(&game).accumulation, goods(&[(Good::Clay, 4)]));
    game.state.phase = Phase::Work;
    begin(&mut game, "clay_digger");
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&4));
    assert!(find(&game).accumulation.is_empty());
}

#[test]
fn i_take_cards_juggler_uses_actual_take_after_retention_and_separate_receipt() {
    for space in ["traveling_players", "p5_build_room_or_traveling_players"] {
        let mut game = fixture(
            [
                vec![CardId::Juggler, CardId::Storyteller],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            3,
            space,
        );
        game.state.players[0].inventory = goods(&[(Good::Food, 9)]);
        begin(&mut game, space);
        choose(&mut game, CardId::Storyteller);
        choose(&mut game, CardId::Juggler);
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Food, 13), (Good::Vegetable, 1)])
        );
        assert_eq!(
            game.state
                .spaces
                .iter()
                .find(|s| s.id == space)
                .unwrap()
                .accumulation,
            goods(&[(Good::Food, 1)])
        );
        let receipt = game.state.lifecycle_trace.iter().find(|e| e.boundary.is_none() && matches!(&e.result,
            Some(rounds::LifecycleResult::AbilityReceipt { source, goods, .. }) if source.card() == CardId::Juggler && goods == &crate::goods(&[(Good::Food, 2)]))).expect("Juggler bonus is an occupation receipt");
        let take = game
            .state
            .trace
            .iter()
            .find(|e| e.stage == Stage::GoodsTakeAfter)
            .unwrap();
        assert_eq!(
            take.goods
                .iter()
                .filter(|b| b.base)
                .map(|b| b.goods.get(&Good::Food).copied().unwrap_or(0))
                .sum::<u32>(),
            2
        );
        assert_eq!(
            receipt.operation.parent_event_id,
            take.operation.as_ref().map(|op| op.event_id)
        );
    }
}

#[test]
fn i_take_cards_juggler_artist_tolls_decline_and_insufficiency() {
    for accept in [true, false] {
        let mut game = fixture(
            [
                vec![CardId::Juggler, CardId::Storyteller],
                vec![CardId::Conjurer, CardId::Dancer],
                vec![CardId::Puppeteer],
                vec![CardId::StreetMusician],
                vec![],
            ],
            3,
            "traveling_players",
        );
        begin(&mut game, "traveling_players");
        drive(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.boundary == Boundary::After)
        });
        if accept {
            choose(&mut game, CardId::Juggler);
        }
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food),
            Some(&if accept { 2 } else { 3 })
        );
        for (owner, amount) in [(1, 2), (2, 1), (3, 1)] {
            assert_eq!(
                game.state.players[owner]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                if accept { amount } else { 0 }
            );
        }
    }
    let mut insufficient = fixture(
        [
            vec![CardId::Juggler],
            vec![CardId::Conjurer, CardId::Dancer],
            vec![CardId::Puppeteer],
            vec![CardId::StreetMusician, CardId::Storyteller],
            vec![],
        ],
        1,
        "traveling_players",
    );
    begin(&mut insufficient, "traveling_players");
    finish(&mut insufficient);
    assert_eq!(
        insufficient.state.players[0].inventory,
        goods(&[(Good::Food, 1)])
    );
    let mut reserved = fixture(
        [
            vec![CardId::Juggler],
            vec![CardId::Conjurer, CardId::Dancer],
            vec![CardId::Puppeteer],
            vec![CardId::StreetMusician, CardId::Storyteller],
            vec![],
        ],
        1,
        "traveling_players",
    );
    reserved.state.players[0].inventory = goods(&[(Good::Food, 3)]);
    begin(&mut reserved, "traveling_players");
    choose(&mut reserved, CardId::Juggler);
    assert!(
        !reserved.action_food_ability_payment_available(0, &goods(&[(Good::Food, 1)])),
        "committed tolls cannot be spent twice before the bonus receipt"
    );
    finish(&mut reserved);
    assert!(reserved.state.players[0].inventory.is_empty());
    let mut zero = fixture(
        [
            vec![CardId::Juggler, CardId::Storyteller],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        1,
        "traveling_players",
    );
    begin(&mut zero, "traveling_players");
    choose(&mut zero, CardId::Storyteller);
    finish(&mut zero);
    assert_eq!(
        zero.state.players[0].inventory,
        goods(&[(Good::Vegetable, 1)])
    );
}

#[test]
fn i_take_cards_juggler_and_dancer_are_exclusive_in_both_orders() {
    for first in [CardId::Juggler, CardId::Dancer] {
        let mut game = fixture(
            [
                vec![CardId::Juggler, CardId::Dancer],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            1,
            "traveling_players",
        );
        begin(&mut game, "traveling_players");
        choose(&mut game, first);
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Food, if first == CardId::Juggler { 2 } else { 4 })])
        );
    }
}
