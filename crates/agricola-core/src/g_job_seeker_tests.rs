use super::*;
fn job() -> CardId {
    CardId::try_from(108035).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("job-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..180 {
        if ready(game) {
            return;
        }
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
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded Job Seeker decision did not settle");
}
fn fixture(two: bool) -> Game {
    let mut game = Game::new(781, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![job(), CardId::DanceInstructor],
        vec![CardId::Patron],
        vec![CardId::Woodcutter],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [(0, job()), (1, CardId::Patron), (2, CardId::Woodcutter)] {
        if !two && owner == 2 {
            continue;
        }
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &goods(&[(Good::Food, 10)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    game.state.current_player = None;
    let round = game.operation("round", None).unwrap();
    game.state.round_context.round_id = round.event_id;
    game.state.lifecycle = std::collections::VecDeque::from([LifecycleStep::new(
        Phase::Work,
        1,
        &round,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    )]);
    game.refresh_lifecycle_state();
    game
}
#[test]
fn g_job_seeker_printed_contract_and_zero_physical_occupation_count() {
    let d = cards::card(job()).expect("Job Seeker executes");
    assert_eq!(d.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(cards::metadata(job()).min_players, Some(4));
    let mut game = fixture(true);
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 0);
    assert_eq!(game.occupation_fee(0, "occupation"), Some(0));
    let activation = game.state.card_table.activation(job()).unwrap().event_id;
    let event = game.allocate_id().unwrap();
    assert!(
        game.state
            .card_table
            .deactivate_occupation(0, job(), activation, event)
            .is_err()
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 0);
    assert!(game.state.card_table.rule_source(0, job()).is_some());
}
fn play_fixture_occupation(game: &mut Game, player: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            player,
            card,
            &goods(&[(Good::Food, 20)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}

#[test]
fn g_job_seeker_played_and_in_hand_differ_for_jack() {
    let mut played = Game::new(41, 0).unwrap();
    played.state.card_table = CardTable::new([
        vec![job(), CardId::JackOfAllTrades],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    play_fixture_occupation(&mut played, 0, job());
    play_fixture_occupation(&mut played, 0, CardId::JackOfAllTrades);
    assert!(played.state.card_table.owned(0).unwrap().contains(&job()));
    assert!(
        played
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    assert_eq!(played.state.card_table.occupation_count(0).unwrap(), 1);

    let mut in_hand = Game::new(41, 0).unwrap();
    in_hand.state.card_table = CardTable::new([
        vec![job(), CardId::JackOfAllTrades],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    play_fixture_occupation(&mut in_hand, 0, CardId::JackOfAllTrades);
    play_fixture_occupation(&mut in_hand, 0, job());
    assert!(in_hand.state.card_table.owned(0).unwrap().contains(&job()));
    assert!(
        !in_hand
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    assert_eq!(in_hand.state.card_table.occupation_count(0).unwrap(), 0);
}

#[test]
fn g_job_seeker_on_table_is_neither_jack_borrow_nor_snitch_target() {
    let mut jack = Game::new(41, 0).unwrap();
    jack.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![job()],
        vec![CardId::ClayWorker],
        vec![],
        vec![],
    ])
    .unwrap();
    for (player, card) in [
        (0, CardId::JackOfAllTrades),
        (1, job()),
        (2, CardId::ClayWorker),
    ] {
        play_fixture_occupation(&mut jack, player, card);
    }
    apply(
        &mut jack,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    until(&mut jack, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let timing = jack.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap();
    let rule_actions::TimingEffect::BorrowOccupation { occupations } = &choice.effect else {
        panic!("Jack borrow options required");
    };
    assert!(
        occupations
            .iter()
            .any(|source| source.card == CardId::ClayWorker)
    );
    assert!(!occupations.iter().any(|source| source.card == job()));
    let forbidden = Command::ChooseEffectOption {
        player: 0,
        key: choice.key,
        option: EffectOption::BorrowOccupation {
            owner: 1,
            card: job(),
        },
    };
    let before = jack.clone();
    assert!(jack.apply("borrow-job-seeker", forbidden).is_err());
    assert_eq!(jack, before);

    let mut snitch = Game::new(41, 0).unwrap();
    snitch.state.card_table = CardTable::new([
        vec![job(), CardId::Woodcutter, CardId::Snitch],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    play_fixture_occupation(&mut snitch, 0, job());
    play_fixture_occupation(&mut snitch, 0, CardId::Woodcutter);
    apply(
        &mut snitch,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut snitch, |g| {
        g.legal_actions().contains(&Command::ChooseCard {
            player: 0,
            card: CardId::Snitch,
            cost: CostChoice::Resources,
        })
    });
    apply(
        &mut snitch,
        Command::ChooseCard {
            player: 0,
            card: CardId::Snitch,
            cost: CostChoice::Resources,
        },
    );
    until(&mut snitch, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Snitch)
        })
    });
    let timing = snitch.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Snitch)
        .unwrap();
    let rule_actions::TimingEffect::DeactivateOccupation { targets } = &choice.effect else {
        panic!("Snitch targets required");
    };
    assert!(targets.contains(&CardId::Woodcutter));
    assert!(!targets.contains(&job()));
    let forbidden = Command::ChooseEffectOption {
        player: 0,
        key: choice.key,
        option: EffectOption::DeactivateOccupation {
            card: job(),
            goods: goods(&[(Good::Food, 5)]),
        },
    };
    let before = snitch.clone();
    assert!(
        snitch
            .apply("turn-job-seeker-face-down", forbidden)
            .is_err()
    );
    assert_eq!(snitch, before);
}

#[test]
fn g_job_seeker_requires_two_distinct_strictly_greater_occupation_counts() {
    let mut game = fixture(false);
    until(&mut game, |g| {
        assert!(!g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == job())
        }));
        g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);

    let mut tied = fixture(true);
    let prepared = tied
        .state
        .card_table
        .prepare_play(
            0,
            CardId::DanceInstructor,
            &goods(&[(Good::Food, 1)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = tied.allocate_id().unwrap();
    tied.state.card_table.commit_play(prepared, event).unwrap();
    assert_eq!(tied.state.card_table.occupation_count(0).unwrap(), 1);
    assert_eq!(tied.state.card_table.occupation_count(1).unwrap(), 1);
    assert_eq!(tied.state.card_table.occupation_count(2).unwrap(), 1);
    until(&mut tied, |g| {
        assert!(!g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == job())
        }));
        g.state.lifecycle.is_empty()
    });
}
#[test]
fn g_job_seeker_paid_grant_keeps_dance_instructor() {
    let mut game = fixture(true);
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == job()))
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == job())
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::DanceInstructor,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::DanceInstructor,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::DanceInstructor)
    );
    assert!(
        !game
            .state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::DanceInstructor)
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 1);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 4);
}

fn simple_occupation(card: CardId) -> bool {
    cards::metadata(card).kind == cards::CardKind::Occupation
        && card != job()
        && cards::on_play(card, 1).is_ok_and(|effects| effects.is_empty())
        && cards::card(card).is_ok_and(|d| {
            d.play_disposition == cards::PlayDisposition::Keep
                && d.prerequisite == cards::Prerequisite::None
                && d.abilities
                    .iter()
                    .all(|a| matches!(a.effect, cards::AbilityEffect::Receive { .. }))
        })
}
fn normal_progress(g: &mut Game) {
    assert!(g.state.round <= 3);
    let command = if let Some(t) = g.timing_observation() {
        t.choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map_or(Command::FinishTiming { player: t.player }, |c| {
                Command::ChooseEffect {
                    player: t.player,
                    key: c.key,
                }
            })
    } else {
        g.legal_actions().into_iter().find(|c|matches!(c,Command::Place{space,..} if ["forest","clay_pit","reed_bank","fishing","grain_seeds","day_laborer","p5_wood_4","p5_clay_3","p5_reed_stone_wood"].contains(&space.as_str()))).unwrap_or_else(||g.recommend().unwrap())
    };
    apply(g, command);
}
fn normal_until(g: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..350 {
        if ready(g) {
            return;
        }
        normal_progress(g);
    }
    panic!("bounded first three rounds");
}
fn turn(g: &mut Game, p: usize, r: u8) {
    normal_until(g, |g| {
        g.state.round == r
            && g.state.current_player == Some(p)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
}
fn normal_card(g: &mut Game, p: usize, card: CardId, space: &str) {
    let worker = g.state.players[p]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        g,
        Command::Place {
            player: p,
            worker,
            space: space.into(),
        },
    );
    normal_until(g, |g| {
        g.legal_actions().iter().any(
            |c| matches!(c,Command::ChooseCard{player,card:actual,..} if *player==p&&*actual==card),
        )
    });
    apply(
        g,
        Command::ChooseCard {
            player: p,
            card,
            cost: CostChoice::Resources,
        },
    );
    normal_until(g, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn g_job_seeker_normal_eg_round_start_counts_and_semantic_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..3000)
        .find(|&seed| {
            let deal = setup::deal_cards_from_pool(seed, &decks, None).unwrap();
            deal.hands[0].contains(&job())
                && (0..3).all(|p| deal.hands[p].iter().any(|&c| simple_occupation(c)))
        })
        .unwrap();
    let mut g = Game::with_decks(seed, 0, decks).unwrap();
    let chosen: [CardId; 3] = std::array::from_fn(|p| {
        *g.state
            .card_table
            .hand(p)
            .unwrap()
            .iter()
            .find(|&&c| simple_occupation(c))
            .unwrap()
    });
    normal_card(&mut g, 0, job(), "occupation");
    assert_eq!(g.state.card_table.occupation_count(0).unwrap(), 0);
    turn(&mut g, 1, 1);
    normal_card(&mut g, 1, chosen[1], "p5_occupation_or_family_growth");
    turn(&mut g, 2, 2);
    normal_card(&mut g, 2, chosen[2], "occupation");
    normal_until(&mut g, |g| {
        g.state.round == 3
            && g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == job()))
    });
    let t = g.timing_observation().unwrap();
    let key = t
        .choices
        .iter()
        .find(|c| c.source_card == job())
        .unwrap()
        .key;
    let command = Command::ChooseEffect { player: 0, key };
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&g).unwrap()).unwrap();
    let result = g.apply("normal-job-grant", command.clone()).unwrap();
    let once = g.clone();
    assert_eq!(
        g.apply("normal-job-grant", command.clone()).unwrap(),
        result
    );
    assert_eq!(g, once);
    assert_eq!(saved.apply("normal-job-grant", command).unwrap(), result);
    for g in [&mut g, &mut saved] {
        normal_until(g, |g| {
            g.legal_actions()
                .iter()
                .any(|c| matches!(c,Command::ChooseCard{card,..} if *card==chosen[0]))
        });
        apply(
            g,
            Command::ChooseCard {
                player: 0,
                card: chosen[0],
                cost: CostChoice::Resources,
            },
        );
        normal_until(g, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(g.state.card_table.occupation_count(0).unwrap(), 1);
    }
    assert_eq!(g, saved);
    g.validate().unwrap();
    assert_eq!(g.record().replay().unwrap().game().state, g.state);
}

#[test]
fn g_job_seeker_does_not_satisfy_occupation_prerequisites_or_spoil_hermit_score() {
    let mut table = CardTable::new([
        vec![job(), CardId::Alms, CardId::Bookshelf],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let prepared = table
        .prepare_play(
            0,
            job(),
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    table.commit_play(prepared, 1).unwrap();
    assert!(
        table
            .prepare_play(
                0,
                CardId::Alms,
                &Inventory::new(),
                CostChoice::Resources,
                None,
                1
            )
            .is_ok()
    );
    assert!(
        table
            .prepare_play(
                0,
                CardId::Bookshelf,
                &goods(&[(Good::Wood, 30)]),
                CostChoice::Resources,
                None,
                1
            )
            .is_err()
    );
    let farm = farm::Farm::new();
    let inventory = Inventory::new();
    let owned = [CardId::Hermit, job()];
    let played = [(CardId::Hermit, 1), (job(), 2)];
    let players = [cards::ScorePlayerContext {
        hand_size: 0,
        family_members: 2,
        external_crops: Inventory::new(),
        worked_people_in_round14: 0,
        goods_harvested_in_round14: 0,
        mastermind_bonus_icon_plays: 0,
        farm: &farm,
        inventory: &inventory,
        housing: &[],
        owned_cards: &owned,
        played_cards: &played,
    }];
    let score = cards::evaluate_end_score(
        &cards::ScoreContext {
            players: &players,
            card_animal_states: &[],
        },
        0,
        cards::BaseScore {
            farm: farm.score(&inventory),
            family: 6,
            begging: 0,
            animals: 0,
        },
    )
    .unwrap();
    assert_eq!(score.cards, 6);
}

#[test]
fn g_job_seeker_before_play_keeps_patron_fee_receipt_then_counts_zero() {
    let mut g = Game::new(781, 0).unwrap();
    g.state.card_table =
        CardTable::new([vec![CardId::Patron, job()], vec![], vec![], vec![], vec![]]).unwrap();
    let prepared = g
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Patron,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let activation = g.allocate_id().unwrap();
    g.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    g.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    apply(
        &mut g,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut g, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ChooseCard{card,..} if *card==job()))
    });
    apply(
        &mut g,
        Command::ChooseCard {
            player: 0,
            card: job(),
            cost: CostChoice::Resources,
        },
    );
    until(&mut g, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(g.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(g.state.card_table.occupation_count(0).unwrap(), 1);
}
