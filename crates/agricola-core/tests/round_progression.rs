use agricola_core::{
    Boundary, Command, CommandSource, Game, Good, LifecycleResult, Phase, RecordDecision,
    RecordedDecision, RuleError,
};
use std::collections::BTreeSet;

fn recommend_until(
    game: &mut Game,
    prefix: &str,
    stop: impl Fn(&agricola_core::Observation) -> bool,
) -> usize {
    for step in 0..6000 {
        let view = game.observe(0).unwrap();
        if stop(&view) {
            return step;
        }
        let command = game
            .recommend()
            .expect("supported complete game must keep progressing");
        game.apply_bot(&format!("{prefix}-{step}"), command)
            .unwrap();
    }
    panic!("simulation failed to terminate");
}
#[test]
#[ignore = "slow release smoke: completes all fourteen rounds"]
fn all_fourteen_rounds_reveal_refill_feed_and_finish_with_real_scores() {
    let mut game = Game::new(0, 3).unwrap();
    let steps = recommend_until(&mut game, "game", |view| view.phase == Phase::GameComplete);
    assert!(steps > 140);
    let view = game.observe(0).unwrap();
    assert_eq!(view.round, 14);
    assert_eq!(view.spaces.len(), 30);
    assert!(game.recommend().is_none());
    assert!(game.legal_actions().is_empty());
    let revealed: Vec<_> = view
        .lifecycle_trace
        .iter()
        .filter_map(|event| match &event.result {
            Some(LifecycleResult::Reveal { space }) if event.boundary.is_none() => {
                Some((event.round, space.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(revealed.len(), 14);
    assert_eq!(
        revealed
            .iter()
            .map(|(_, s)| s)
            .collect::<BTreeSet<_>>()
            .len(),
        14
    );
    let feeding: Vec<_> = view
        .lifecycle_trace
        .iter()
        .filter_map(|event| match event.result {
            Some(LifecycleResult::Feeding {
                required,
                paid,
                begging,
            }) if event.boundary.is_none() => {
                Some((event.round, event.actor.unwrap(), required, paid, begging))
            }
            _ => None,
        })
        .collect();
    assert_eq!(feeding.len(), 30);
    assert_eq!(
        feeding.iter().map(|f| f.0).collect::<BTreeSet<_>>(),
        [4, 7, 9, 11, 13, 14].into()
    );
    for (_, _, required, paid, begging) in &feeding {
        assert_eq!(paid + begging, *required);
    }
    let outcome = view.outcome.unwrap();
    assert_eq!(outcome.scores.len(), 5);
    for score in &outcome.scores {
        let player = &view.players[score.player];
        assert_eq!(score.family, player.workers.len() as i32 * 3);
        assert_eq!(score.begging, -3 * player.begging as i32);
        let animals: i32 = [
            (Good::Sheep, [1, 4, 6, 8]),
            (Good::Boar, [1, 3, 5, 7]),
            (Good::Cattle, [1, 2, 4, 6]),
        ]
        .into_iter()
        .map(|(good, thresholds)| {
            let count = player.inventory.get(&good).copied().unwrap_or(0);
            if count == 0 {
                -1
            } else {
                thresholds
                    .iter()
                    .filter(|&&threshold| count >= threshold)
                    .count() as i32
            }
        })
        .sum();
        assert_eq!(score.animals, animals);
        assert!(!player.housing_pending);
        agricola_core::livestock::validate_housing(
            &agricola_core::cards::animal_capacities(&player.farm, &view.cards.owned[score.player])
                .unwrap(),
            &player.inventory,
            &agricola_core::livestock::HousingPlan {
                placements: player.housing.clone(),
                released: Default::default(),
            },
        )
        .unwrap();
        assert_eq!(
            score.total,
            i64::from(score.farm.total() + score.family + score.begging + score.animals)
                + score.cards
        );
    }
    let best = outcome.scores.iter().map(|s| s.total).max().unwrap();
    assert_eq!(
        outcome.winners,
        outcome
            .scores
            .iter()
            .filter(|s| s.total == best)
            .map(|s| s.player)
            .collect::<Vec<_>>()
    );
    assert!(matches!(
        game.apply_bot("postgame", Command::Advance),
        Err(RuleError::SliceComplete)
    ));
    game.validate().unwrap();
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.observe(0).unwrap().outcome, Some(outcome));
    let mut invalid = game.record();
    invalid.commands.push(RecordedDecision {
        id: "after-game".into(),
        command: RecordDecision::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
        source: CommandSource::Human,
    });
    assert!(matches!(invalid.replay(), Err(RuleError::InvalidRecord(_))));
}
#[test]
fn round_two_resets_occupancy_and_refills_preserved_accumulations() {
    let mut game = Game::new(29, 0).unwrap();
    recommend_until(&mut game, "work1", |v| v.phase == Phase::WorkPhaseComplete);
    let before = game.observe(0).unwrap();
    assert!(before.outcome.is_none());
    assert_eq!(before.legal_actions, vec![Command::Advance]);
    let starter = before.starting_player;
    let mut phases = BTreeSet::new();
    for step in 0..80 {
        let view = game.observe(0).unwrap();
        if view.phase == Phase::Work && view.round == 2 && view.lifecycle.is_none() {
            break;
        }
        phases.insert(format!("{:?}", view.phase));
        game.apply_bot(&format!("lifecycle-{step}"), Command::Advance)
            .unwrap();
    }
    let after = game.observe(0).unwrap();
    assert_eq!((after.round, after.phase), (2, Phase::Work));
    assert_eq!(after.current_player, Some(starter));
    assert_eq!(after.round_starting_player, starter);
    assert!(
        after
            .players
            .iter()
            .all(|p| p.workers.iter().all(Option::is_none))
    );
    assert!(after.spaces.iter().all(|s| s.occupants.is_empty()));
    for space in &before.spaces {
        let next = after.spaces.iter().find(|s| s.id == space.id).unwrap();
        for good in [
            Good::Wood,
            Good::Clay,
            Good::Reed,
            Good::Stone,
            Good::Grain,
            Good::Vegetable,
            Good::Food,
            Good::Sheep,
            Good::Boar,
            Good::Cattle,
        ] {
            assert_eq!(
                next.accumulation.get(&good).copied().unwrap_or(0),
                space.accumulation.get(&good).copied().unwrap_or(0)
                    + space.refill.get(&good).copied().unwrap_or(0)
            );
        }
    }
    assert!(phases.contains("ReturnHome"));
    assert!(phases.contains("RoundEnd"));
    assert!(phases.contains("RoundStart"));
    assert!(phases.contains("Replenish"));
    let targets: Vec<_> = after
        .lifecycle_trace
        .iter()
        .map(|e| (&e.operation.target, e.boundary))
        .collect();
    let replenish_end = targets
        .iter()
        .rposition(|(target, boundary)| {
            target.as_str() == "replenish-phase" && *boundary == Some(Boundary::End)
        })
        .unwrap();
    let work_start = targets
        .iter()
        .rposition(|(target, boundary)| {
            target.as_str() == "work-phase" && *boundary == Some(Boundary::Start)
        })
        .unwrap();
    let work_before = targets
        .iter()
        .rposition(|(target, boundary)| {
            target.as_str() == "work-phase" && *boundary == Some(Boundary::Before)
        })
        .unwrap();
    assert!(replenish_end < work_before && work_before < work_start);
}

#[test]
fn raw_conversion_undo_retains_prior_placements_and_retries_do_not_repeat_it() {
    let mut game = Game::new(0, 0).unwrap();
    for (player, space) in ["grain_seeds", "forest", "clay_pit", "reed_bank", "fishing"]
        .into_iter()
        .enumerate()
    {
        game.apply(
            &format!("place-{player}"),
            Command::Place {
                player,
                worker: 0,
                space: space.into(),
            },
        )
        .unwrap();
        for step in 0..30 {
            if game.observe(0).unwrap().pending.is_none() {
                break;
            }
            game.apply(&format!("resolve-{player}-{step}"), Command::Advance)
                .unwrap();
        }
    }
    let before = game.observe(0).unwrap();
    assert_eq!(before.current_player, Some(0));
    assert!(before.undo_barrier_warning.is_some());
    let record_len = game.record().commands.len();
    let command = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    let accepted = game.apply("raw", command.clone()).unwrap();
    for step in 0..3 {
        game.apply(&format!("raw-step-{step}"), Command::Advance)
            .unwrap();
    }
    assert_eq!(
        game.observe(0).unwrap().players[0]
            .inventory
            .get(&Good::Grain),
        None
    );
    game.apply("undo-raw", Command::Undo { player: 0 }).unwrap();
    assert_eq!(game.record().commands.len(), record_len);
    assert_eq!(game.observe(0).unwrap().players, before.players);
    assert!(
        game.record()
            .commands
            .iter()
            .all(|c| !matches!(c.command, agricola_core::RecordDecision::ConvertRaw { .. }))
    );
    let after_undo = game.clone();
    assert_eq!(game.apply("raw", command).unwrap(), accepted);
    assert_eq!(game, after_undo);
    game.validate().unwrap();
    assert_eq!(
        game.record().replay().unwrap().observe(0).unwrap().players,
        before.players
    );
}
#[test]
#[ignore = "slow lifecycle smoke: crosses a shuffled round boundary"]
fn lifecycle_undo_remains_available_until_revealing_the_next_shuffled_card() {
    let mut game = Game::new(7, 0).unwrap();
    for step in 0..200 {
        if game.observe(0).unwrap().phase == Phase::WorkPhaseComplete {
            break;
        }
        let command = game.recommend().unwrap();
        game.apply(&format!("human-{step}"), command).unwrap();
    }
    let actor = game.observe(0).unwrap().undo_available_for.unwrap();
    for step in 0..80 {
        if game
            .observe(0)
            .unwrap()
            .undo_barrier_warning
            .as_deref()
            .is_some_and(|message| message.contains("shuffled"))
        {
            break;
        }
        game.apply(&format!("end-round-{step}"), Command::Advance)
            .unwrap();
    }
    let before = game.observe(0).unwrap();
    assert_eq!(before.round, 2);
    assert_eq!(before.spaces.len(), 17);
    assert_eq!(before.undo_available_for, Some(actor));
    let mut revealed = game.clone();
    revealed.apply("reveal", Command::Advance).unwrap();
    assert_eq!(revealed.observe(0).unwrap().spaces.len(), 18);
    assert_eq!(
        revealed.apply("cannot-undo", Command::Undo { player: actor }),
        Err(RuleError::UndoUnavailable)
    );
    game.apply("undo-before-reveal", Command::Undo { player: actor })
        .unwrap();
    assert_eq!(game.observe(0).unwrap().round, 1);
    assert_eq!(game.observe(0).unwrap().phase, Phase::Work);
    assert_eq!(game.observe(0).unwrap().current_player, Some(actor));
    assert!(
        game.record()
            .commands
            .iter()
            .all(|c| !c.id.starts_with("end-round"))
    );
    game.validate().unwrap();
    revealed.validate().unwrap();
}
