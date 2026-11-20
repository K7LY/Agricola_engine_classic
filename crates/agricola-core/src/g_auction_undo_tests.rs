use super::*;

#[test]
fn auction_bid_undo_survives_restore_without_publishing_unrevealed_bids() {
    let mut game = crate::g_auctioneer_tests::fixture(0);
    let auction = game.observe(0).unwrap().auction.expect("auction").auction;
    let first = Command::BidAuction {
        player: 0,
        auction,
        food: 4,
    };
    let withdrawn = Command::BidAuction {
        player: 1,
        auction,
        food: 5,
    };
    game.apply("first-bid", first).unwrap();
    let receipt = game.apply("withdrawn-bid", withdrawn.clone()).unwrap();
    game.apply("undo-bid", Command::Undo { player: 1 }).unwrap();

    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(
        restored.observe(0).unwrap().auction.unwrap().own_bid,
        Some(4)
    );
    let view = restored.observe(1).unwrap().auction.unwrap();
    assert_eq!(view.own_bid, None);
    assert_eq!(view.submitted, [true, false, false, false, false]);
    assert!(
        restored
            .record()
            .commands
            .iter()
            .all(|d| !matches!(d.command, RecordDecision::BidAuction { .. }))
    );
    assert_eq!(restored.apply("withdrawn-bid", withdrawn).unwrap(), receipt);
    assert_eq!(restored.observe(1).unwrap().auction.unwrap().own_bid, None);

    for (player, food) in [(1, 2), (2, 6), (3, 0)] {
        let command = Command::BidAuction {
            player,
            auction,
            food,
        };
        let id = format!("replacement-{player}");
        game.apply(&id, command.clone()).unwrap();
        restored.apply(&id, command).unwrap();
    }
    let last = Command::BidAuction {
        player: 4,
        auction,
        food: 3,
    };
    for current in [&mut game, &mut restored] {
        current.apply("last-bid", last.clone()).unwrap();
        current
            .apply("undo-last", Command::Undo { player: 4 })
            .unwrap();
        let view = current.observe(4).unwrap().auction.unwrap();
        assert_eq!(view.submitted, [true, true, true, true, false]);
        assert_eq!(view.own_bid, None);
        current
            .apply(
                "final-bid",
                Command::BidAuction {
                    player: 4,
                    auction,
                    food: 0,
                },
            )
            .unwrap();
    }
    assert_eq!(game, restored);
    assert!(
        restored
            .record()
            .commands
            .iter()
            .all(|d| !matches!(d.command, RecordDecision::BidAuction { .. }))
    );
    let mut restored: Game =
        serde_json::from_value(serde_json::to_value(&restored).unwrap()).unwrap();
    for n in 0..150 {
        if restored
            .record()
            .commands
            .iter()
            .any(|d| matches!(d.command, RecordDecision::BidAuction { .. }))
        {
            break;
        }
        let command = restored.recommend().expect("reveal continuation");
        let id = format!("reveal-{n}");
        game.apply(&id, command.clone()).unwrap();
        restored.apply(&id, command).unwrap();
    }
    assert_eq!(game, restored);
    let bids: Vec<_> = restored
        .record()
        .commands
        .into_iter()
        .filter_map(|entry| match entry.command {
            RecordDecision::BidAuction { player, food, .. } => Some((player, food)),
            _ => None,
        })
        .collect();
    assert_eq!(bids, [(0, 4), (1, 2), (2, 6), (3, 0), (4, 0)]);
    assert!(
        restored
            .apply("undo-after-reveal", Command::Undo { player: 4 })
            .is_err()
    );
}
