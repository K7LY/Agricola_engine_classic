use super::*;
use crate::occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease};

fn fixture() -> (Game, OccupationLease) {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![CardId::Herald],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [(0, CardId::JackOfAllTrades), (1, CardId::Herald)] {
        let ready = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, id).unwrap();
    }
    let id = game.allocate_id().unwrap();
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game
                .state
                .card_table
                .physical_rule_source(1, CardId::Herald)
                .unwrap(),
            event_id: id,
        },
        expiry: LeaseExpiry::WorkTurnEnd { event_id: 700 },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    (game, lease)
}

#[test]
fn cz_jack_round_borrower_can_inspect_without_exposing_the_deck_to_other_players() {
    let (mut game, lease) = fixture();
    game.begin_attempt(0);
    let command = Command::InspectFutureRounds {
        player: 0,
        source_card: CardId::Herald,
    };
    assert!(game.legal_actions_for(0).unwrap().contains(&command));
    game.apply("borrowed-round-inspect", command).unwrap();
    assert!(game.undo.is_none());
    assert!(game.observe(0).unwrap().private_rounds.is_some());
    for viewer in 1..PLAYER_COUNT {
        assert!(game.observe(viewer).unwrap().private_rounds.is_none());
    }
    let saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(
        saved.observe(0).unwrap().private_rounds,
        game.observe(0).unwrap().private_rounds
    );
    game.state.card_table.expire_occupation_lease(lease.expiry);
    assert!(game.observe(0).unwrap().private_rounds.is_none());
    assert!(
        game.private_round_choices(1)
            .iter()
            .any(|c| matches!(c, Command::InspectFutureRounds { .. }))
    );
}

#[test]
fn cz_jack_round_original_owner_has_the_final_order_and_restores_the_current_turn() {
    use crate::future_rounds::PrivateRoundOrder;
    let (mut game, _) = fixture();
    let current = game.state.current_player;
    game.apply(
        "inspect-order",
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    )
    .unwrap();
    let expected = game.private_round_observation(0).unwrap();
    let mut proposed: Vec<_> = expected.schedule.iter().map(|card| card.round).collect();
    proposed.swap(0, 1);
    let before = game.round_order.clone();
    game.apply(
        "borrowed-order-proposal",
        Command::ReorderFutureRounds {
            player: 0,
            order: PrivateRoundOrder {
                expected,
                positions: proposed.clone(),
            },
        },
    )
    .unwrap();
    assert!(
        (game.round_order) == (before),
        "complete test state changed"
    );
    assert_eq!(game.state.current_player, Some(1));
    assert!(game.private_round_observation(0).is_none());
    assert!(game.private_round_observation(2).is_none());
    let expected = game.private_round_observation(1).unwrap();
    assert_eq!(expected.proposed_positions, Some(proposed.clone()));
    let identity: Vec<_> = expected.schedule.iter().map(|card| card.round).collect();
    let command = Command::ReorderFutureRounds {
        player: 1,
        order: PrivateRoundOrder {
            expected,
            positions: identity,
        },
    };
    let public = game.record_decision(&command).unwrap().unwrap();
    assert_eq!(public.resolve(&game).unwrap(), command);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("original-order-final", command.clone()).unwrap();
    assert_eq!(
        game.apply("original-order-final", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("original-order-final", command).unwrap(),
        receipt
    );
    assert!((game) == (restored), "complete test state changed");
    assert!(
        (game.round_order) == (before),
        "complete test state changed"
    );
    assert_eq!(game.state.current_player, current);
    assert!(game.private_round_order_waiting().is_none());
    assert!(game.undo.is_none());
}

#[test]
fn cz_jack_round_only_original_owner_can_accept_the_borrowed_proposal() {
    use crate::future_rounds::PrivateRoundOrder;
    let (mut game, lease) = fixture();
    game.apply(
        "inspect-accept",
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    )
    .unwrap();
    let expected = game.private_round_observation(0).unwrap();
    let initial = expected.schedule.clone();
    let mut proposed: Vec<_> = initial.iter().map(|card| card.round).collect();
    proposed.swap(0, 1);
    game.apply(
        "propose-accept",
        Command::ReorderFutureRounds {
            player: 0,
            order: PrivateRoundOrder {
                expected,
                positions: proposed.clone(),
            },
        },
    )
    .unwrap();
    let expected = game.private_round_observation(1).unwrap();
    let owner_command = Command::ReorderFutureRounds {
        player: 1,
        order: PrivateRoundOrder {
            expected: expected.clone(),
            positions: proposed.clone(),
        },
    };
    let before = game.clone();
    assert!(
        game.apply(
            "borrower-cannot-finalize",
            Command::ReorderFutureRounds {
                player: 0,
                order: PrivateRoundOrder {
                    expected,
                    positions: proposed.clone()
                }
            }
        )
        .is_err()
    );
    assert!((game) == (before), "complete test state changed");
    let mut expired = game.clone();
    expired
        .state
        .card_table
        .expire_occupation_lease(lease.expiry);
    let expired_before = expired.clone();
    assert!(
        expired
            .apply("expired-order-approval", owner_command.clone())
            .is_err()
    );
    assert_eq!(expired, expired_before);
    game.apply("owner-accept", owner_command).unwrap();
    for (destination, position) in initial.iter().zip(proposed) {
        let selected = initial.iter().find(|card| card.round == position).unwrap();
        assert_eq!(
            game.round_order[usize::from(destination.round - 1)],
            selected.space
        );
    }
    assert_eq!(game.state.current_player, Some(0));
}

#[test]
fn cz_jack_round_copied_seer_inspects_one_card_without_repeating_its_play_effect() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![CardId::Seeress],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [(0, CardId::JackOfAllTrades), (1, CardId::Seeress)] {
        let ready = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, id).unwrap();
    }
    let id = game.allocate_id().unwrap();
    game.state
        .card_table
        .install_occupation_lease(OccupationLease {
            source: BorrowedRuleSource {
                jack: game
                    .state
                    .card_table
                    .physical_rule_source(0, CardId::JackOfAllTrades)
                    .unwrap(),
                copied: game
                    .state
                    .card_table
                    .physical_rule_source(1, CardId::Seeress)
                    .unwrap(),
                event_id: id,
            },
            expiry: LeaseExpiry::WorkTurnEnd { event_id: 700 },
        })
        .unwrap();
    game.apply(
        "copied-seer-inspect",
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Seeress,
        },
    )
    .unwrap();
    let observed = game.private_round_observation(0).unwrap();
    assert_eq!(observed.schedule.len(), 1);
    assert!(game.private_round_order_waiting().is_none());
    assert!(
        !game
            .private_round_choices(0)
            .iter()
            .any(|c| matches!(c, Command::ReorderFutureRounds { .. }))
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), None);
}
