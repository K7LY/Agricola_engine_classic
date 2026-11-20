//! Actual feeding payment governs relief; family food requirements stay intact.
use super::*;

const CARD: u32 = 105005;
fn id() -> CardId {
    CardId::try_from(CARD).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("o-vagabond-{}", game.ledger.len()), command)
        .unwrap();
}
fn settle(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..250 {
        if stop(game) {
            return;
        }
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
        } else if let Some(feed) = game.feeding_observation() {
            Command::Feed {
                player: feed.player,
                food: feed.required.min(feed.available_food),
            }
        } else {
            Command::Advance
        };
        apply(game, command);
    }
    panic!("bounded feeding continuation");
}
fn feeding(owner: usize) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[owner].push(id());
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            owner,
            id(),
            &game.state.players[owner].inventory,
            cards::CostChoice::Resources,
            game.card_play_conditions(owner, Some(0)),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    settle(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feed| feed.player == owner)
    });
    game
}
#[test]
fn o_vagabond_is_a_normal_one_player_occupation() {
    let definition = cards::card(id()).expect("Lovable Vagabond must execute");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
}
#[test]
fn o_vagabond_reduces_one_real_shortfall_and_never_changes_required_food() {
    for (owner, available, expected) in [(0, 2, 1), (1, 3, 0)] {
        let mut game = feeding(owner);
        let feed = game.feeding_observation().unwrap();
        assert_eq!((feed.required, feed.available_food), (4, available));
        let command = Command::Feed {
            player: owner,
            food: available,
        };
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let accepted = game.apply("feed-relief", command.clone()).unwrap();
        restored.apply("feed-relief", command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(game.apply("feed-relief", command).unwrap(), accepted);
        assert!(game == once, "an accepted Feed retry preserves the game");
        for candidate in [&mut game, &mut restored] {
            settle(candidate, |game| {
                game.state.lifecycle_trace.iter().any(|event| {
                    event.actor == Some(owner)
                        && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
                })
            });
        }
        assert!(game == restored, "resumed feeding preserves the game");
        assert_eq!(game.state.players[owner].begging, expected);
        assert_eq!(
            game.state.players[owner]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .any(|event| event.actor == Some(owner)
                    && event.result
                        == Some(LifecycleResult::Feeding {
                            required: 4,
                            paid: available,
                            begging: expected
                        }))
        );
    }
}
#[test]
fn o_vagabond_does_not_reward_withholding_available_food() {
    let mut game = feeding(0);
    apply(&mut game, Command::Feed { player: 0, food: 1 });
    settle(&mut game, |game| {
        game.state.lifecycle_trace.iter().any(|event| {
            event.actor == Some(0) && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
        })
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[0].begging, 3);
}

fn normal_step(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map(|choice| Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    if let Some(feed) = game.feeding_observation() {
        return Command::Feed {
            player: feed.player,
            food: feed.required.min(feed.available_food),
        };
    }
    let legal = game.legal_actions();
    legal
        .iter()
        .find(|command| match command {
            Command::Place { space, .. } => game.state.spaces.iter().any(|candidate| {
                candidate.id == *space
                    && (!candidate.refill.is_empty() || !candidate.immediate.is_empty())
            }),
            _ => false,
        })
        .or_else(|| {
            legal
                .iter()
                .find(|command| matches!(command, Command::FinishAction { .. }))
        })
        .cloned()
        .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
}
#[test]
fn o_vagabond_normal_e_o_deal_feed_save_retry_undo_public_record() {
    let seed = 4;
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::O]).unwrap();
    assert!(game.state.card_table.hand(0).unwrap().contains(&id()));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    for _ in 0..100 {
        if game
            .legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ChooseCard { .. }))
        {
            break;
        }
        let command = normal_step(&game);
        apply(&mut game, command);
    }
    let play = game
        .card_choices_for_card_at(0, "occupation", id())
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play);
    for _ in 0..1800 {
        if game
            .feeding_observation()
            .is_some_and(|feed| feed.player == 0)
        {
            break;
        }
        let command = normal_step(&game);
        apply(&mut game, command);
    }
    assert_eq!(game.round(), 4);
    let feed = game
        .feeding_observation()
        .expect("first harvest feeds the real family");
    assert_eq!(feed.player, 0);
    assert_eq!(feed.required, 4);
    let checkpoint = game.clone();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::Feed {
        player: 0,
        food: feed.required.min(feed.available_food),
    };
    let accepted = game.apply("normal-feed", command.clone()).unwrap();
    restored.apply("normal-feed", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("normal-feed", command).unwrap(), accepted);
    assert!(game == once, "an accepted Feed retry preserves the game");
    for candidate in [&mut game, &mut restored] {
        settle(candidate, |game| {
            game.feeding_observation()
                .is_some_and(|feed| feed.player == 1)
        });
    }
    assert!(game == restored, "resumed feeding preserves the game");
    let paid = feed.required.min(feed.available_food);
    assert_eq!(game.state.players[0].begging, (4 - paid).saturating_sub(1));
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "public replay preserves feeding state"
    );
    assert!(
        replay.record() == record,
        "public replay preserves the record"
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == checkpoint.state,
        "Undo restores the feeding checkpoint"
    );
    assert!(
        restored.record() == checkpoint.record(),
        "Undo restores the prior public record"
    );
}
