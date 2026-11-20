use super::*;
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("k-cattle-{}", game.ledger.len()), command)
        .unwrap();
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..100 {
        if stop(game) {
            return;
        }
        apply(game, Command::Advance);
    }
    panic!("Cattle Breeder action did not reach its boundary");
}
#[test]
fn k_cattle_breeder_normal_k_hand_save_retry_undo_and_public_record() {
    let breeder = CardId::try_from(101295).unwrap();
    let seed = (0..200)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&breeder)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c, Command::ChooseCard { card, .. } if *card == breeder))
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: breeder,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| g.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&1));
    let command = Command::ChooseHousing {
        player: 0,
        plan: game.housing_observation().unwrap().recommended,
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game
        .apply("cattle-normal-housing", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("cattle-normal-housing", command.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        restored.apply("cattle-normal-housing", command).unwrap(),
        accepted
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    game.validate().unwrap();
    restored.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
