use super::*;

struct TempDirectory(PathBuf);

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn apply_and_record(game: &mut Game, save: &mut Save, command: Command) {
    let id = format!("setup-{}", save.recovery_commands.len());
    game.apply(&id, command.clone()).unwrap();
    save.recovery_commands.push(RecoveryCommand {
        id,
        command,
        source: CommandSource::Human,
    });
}

#[test]
fn auction_undo_and_secret_bid_survive_cli_save_reconstruction() {
    let card: CardId = "108008".parse().unwrap();
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..1000)
        .find(|&seed| {
            Game::with_decks(seed, 0, decks.clone())
                .unwrap()
                .initial_setup_snapshot()
                .unwrap()
                .hands[0]
                .contains(&card)
        })
        .unwrap();
    let mut save = Save {
        format: SAVE_FORMAT.into(),
        engine_revision: ENGINE_REVISION.into(),
        seed,
        starting_player: 0,
        decks: decks.clone(),
        recovery_commands: vec![],
    };
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply_and_record(
        &mut game,
        &mut save,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    for _ in 0..150 {
        if let Some(command) = game.legal_actions().into_iter().find(
            |c| matches!(c, Command::ChooseCard { player: 0, card: selected, .. } if *selected == card),
        ) {
            apply_and_record(&mut game, &mut save, command);
            break;
        }
        let command = game.recommend().expect("occupation continuation");
        apply_and_record(&mut game, &mut save, command);
    }
    for _ in 0..5000 {
        if game.observe(0).unwrap().auction.is_some() {
            break;
        }
        let command = game.recommend().expect("continuation to round seven");
        apply_and_record(&mut game, &mut save, command);
    }
    let auction = game.observe(0).unwrap().auction.expect("scheduled auction");
    let bidder = auction.player;
    let bid_food = game
        .observe(bidder)
        .unwrap()
        .auction
        .unwrap()
        .maximum_bid
        .min(1);
    let bid = Command::BidAuction {
        player: bidder,
        auction: auction.auction,
        food: bid_food,
    };
    apply_and_record(&mut game, &mut save, bid);
    let temp = TempDirectory(std::env::temp_dir().join(format!(
        "agricola-auction-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    )));
    fs::create_dir(&temp.0).unwrap();
    let store = Store::open(&temp.0.join("game.json"), false).unwrap();
    store.write(&save, true).unwrap();
    let mut restored = Session::load(&store, CommandSource::Human).unwrap().game;
    assert_eq!(
        restored.observe(bidder).unwrap().auction.unwrap().own_bid,
        Some(bid_food)
    );
    let other = (bidder + 1) % PLAYER_COUNT;
    assert_eq!(
        restored.observe(other).unwrap().auction.unwrap().own_bid,
        None
    );
    assert!(
        restored
            .record()
            .commands
            .iter()
            .all(|d| !matches!(d.command, agricola_core::RecordDecision::BidAuction { .. }))
    );
    assert_eq!(
        restored.observe(other).unwrap(),
        game.observe(other).unwrap()
    );
    let undo = Command::Undo { player: bidder };
    apply_and_record(&mut restored, &mut save, undo);
    store.write(&save, false).unwrap();
    let resumed = Session::load(&store, CommandSource::Human).unwrap().game;
    let view = resumed.observe(bidder).unwrap().auction.unwrap();
    assert_eq!(view.own_bid, None);
    assert!(!view.submitted[bidder]);
    assert!(
        resumed
            .record()
            .commands
            .iter()
            .all(|d| !matches!(d.command, agricola_core::RecordDecision::BidAuction { .. }))
    );
}
