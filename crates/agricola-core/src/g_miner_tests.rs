use super::*;
#[test]
fn g_miner_printed_return_home_contract() {
    let id = CardId::try_from(108040).unwrap();
    let d = cards::card(id).expect("Miner executes");
    assert_eq!(d.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(d.abilities.len(), 1);
    assert_eq!(d.abilities[0].trigger.target, cards::Target::ReturnHome);
    assert_eq!(d.abilities[0].trigger.boundary, Boundary::End);
    assert_eq!(d.abilities[0].execution, abilities::Execution::Optional);
    assert_eq!(d.abilities[0].limit, cards::Limit::None);
}

fn apply(g: &mut Game, c: Command) {
    g.apply(&format!("miner-{}", g.ledger.len()), c.clone())
        .unwrap_or_else(|error| panic!("{c:?}: {error}"));
}
fn until(g: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if ready(g) {
            return;
        }
        let c = if let Some(t) = g.timing_observation() {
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
            g.recommend().unwrap_or(Command::Advance)
        };
        apply(g, c);
    }
    panic!("bounded Miner fixture did not settle");
}
fn activate(g: &mut Game, owner: usize, card: CardId, round: u8) {
    let prepared = g
        .state
        .card_table
        .prepare_play(
            owner,
            card,
            &goods(&[(Good::Food, 10)]),
            CostChoice::Resources,
            Some(0),
            round,
        )
        .unwrap();
    let event = g.allocate_id().unwrap();
    g.state.card_table.commit_play(prepared, event).unwrap();
}
fn fixture(understudy: bool) -> Game {
    let mut g = Game::new(422, 0).unwrap();
    until(&mut g, |g| {
        g.state.lifecycle.is_empty() && g.state.current_player == Some(0)
    });
    g.state.card_table = CardTable::new([
        vec![
            CardId::Miner,
            CardId::Understudy,
            CardId::StoneTrader,
            CardId::Dovecote,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut g, 0, CardId::Miner, 1);
    if understudy {
        activate(&mut g, 0, CardId::Understudy, 1);
    }
    g.state.round = 11;
    for (id, n) in [("stone_1", 3), ("stone_2", 4)] {
        let mut s = round_space(id);
        s.accumulation = goods(&[(Good::Stone, n)]);
        g.state.spaces.push(s);
    }
    g
}
fn use_day(g: &mut Game, worker: usize) {
    g.state.current_player = Some(0);
    apply(
        g,
        Command::Place {
            player: 0,
            worker,
            space: "day_laborer".into(),
        },
    );
    until(g, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
fn enter_return(g: &mut Game) {
    g.state.current_player = None;
    let op = g
        .operation("return-home-phase", Some(g.state.round_context.round_id))
        .unwrap();
    let event = rounds::LifecycleEvent {
        action_cause: None,
        operation: op,
        boundary: Some(Boundary::End),
        round: g.state.round,
        actor: None,
        subject: None,
        result: None,
    };
    g.enter_timing(rule_actions::TimingContext::from_lifecycle(&event).unwrap())
        .unwrap();
}
fn choose(g: &Game, space: &str) -> Command {
    let t = g.timing_observation().unwrap();
    let c = t
        .choices
        .iter()
        .find(|c| c.source_card == CardId::Miner)
        .unwrap();
    Command::ChooseEffectOption {
        player: t.player,
        key: c.key,
        option: rule_actions::EffectOption::ActionSpace {
            space: space.into(),
        },
    }
}
#[test]
fn g_miner_requires_completed_own_day_labourer_and_current_printed_stone() {
    let mut g = fixture(false);
    let source = g
        .state
        .card_table
        .physical_rule_source(0, CardId::Miner)
        .unwrap();
    let source = occupation_sources::RuleSource::Physical { source };
    assert!(g.miner_stone_spaces(source).is_empty());
    use_day(&mut g, 0);
    assert_eq!(g.miner_stone_claims(source).len(), 1);
    assert_eq!(g.miner_stone_spaces(source), vec!["stone_1", "stone_2"]);
    let mut unrevealed = g.clone();
    unrevealed
        .state
        .spaces
        .retain(|space| space.id != "stone_2");
    assert_eq!(unrevealed.miner_stone_spaces(source), vec!["stone_1"]);
    g.state.players[1].workers[0] = Some("stone_2".into());
    assert_eq!(g.miner_stone_spaces(source), vec!["stone_1", "stone_2"]);
    g.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "stone_1")
        .unwrap()
        .accumulation
        .clear();
    assert_eq!(g.miner_stone_spaces(source), vec!["stone_2"]);
    g.state.round_context.work_trace_start = g.state.trace.len();
    assert!(g.miner_stone_spaces(source).is_empty());
}
#[test]
fn g_miner_claim_choice_save_retry_undo_and_actual_all_stone_receipt() {
    let mut g = fixture(false);
    activate(&mut g, 0, CardId::StoneTrader, 1);
    use_day(&mut g, 0);
    enter_return(&mut g);
    let command = choose(&g, "stone_2");
    let before = g.state.clone();
    let accepted = g.apply("miner-choice", command.clone()).unwrap();
    let once = g.clone();
    assert_eq!(g.apply("miner-choice", command.clone()).unwrap(), accepted);
    assert_eq!(g, once);
    apply(&mut g, Command::Undo { player: 0 });
    assert_eq!(g.state, before);
    apply(&mut g, command);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&g).unwrap()).unwrap();
    for game in [&mut g, &mut restored] {
        until(game, |g| {
            assert!(!g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::StoneTrader)
            }));
            g.state.lifecycle.is_empty()
        });
    }
    assert_eq!(g, restored);
    assert_eq!(g.state.players[0].inventory.get(&Good::Stone), Some(&4));
    assert!(
        g.state
            .spaces
            .iter()
            .find(|s| s.id == "stone_2")
            .unwrap()
            .accumulation
            .is_empty()
    );
    assert_eq!(
        g.state
            .spaces
            .iter()
            .find(|s| s.id == "stone_1")
            .unwrap()
            .accumulation
            .get(&Good::Stone),
        Some(&3)
    );
    assert!(g.state.lifecycle_trace.iter().any(|e|matches!(&e.result,Some(LifecycleResult::CardActionSpaceReceipt{claim:Some(claim),goods,..}) if claim.source.card()==CardId::Miner && goods.get(&Good::Stone)==Some(&4))));
}
#[test]
fn g_miner_each_actual_day_use_has_one_independent_claim() {
    let mut g = fixture(true);
    use_day(&mut g, 0);
    use_day(&mut g, 1);
    enter_return(&mut g);
    let source = occupation_sources::RuleSource::Physical {
        source: g
            .state
            .card_table
            .physical_rule_source(0, CardId::Miner)
            .unwrap(),
    };
    assert_eq!(g.miner_stone_claims(source).len(), 2);
    let c = choose(&g, "stone_1");
    apply(&mut g, c);
    until(&mut g, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Miner))
    });
    assert_eq!(g.miner_stone_claims(source).len(), 1);
    let c = choose(&g, "stone_2");
    apply(&mut g, c);
    until(&mut g, |g| g.state.lifecycle.is_empty());
    assert_eq!(g.state.players[0].inventory.get(&Good::Stone), Some(&7));
    assert!(g.miner_stone_claims(source).is_empty());
}
#[test]
fn g_miner_guest_day_labourer_use_creates_a_real_claim() {
    let mut g = fixture(false);
    g.state.players[0].guest_workers.push(GuestWorker {
        use_decision: worker_availability::GuestUseDecision::Accepted,
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        round: g.state.round,
        space: None,
    });
    g.state.current_player = Some(0);
    let command = Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "day_laborer".into(),
    };
    assert!(g.legal_actions().contains(&command));
    apply(&mut g, command);
    until(&mut g, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    let source = g.state.card_table.rule_source(0, CardId::Miner).unwrap();
    assert_eq!(g.miner_stone_claims(source).len(), 1);
    enter_return(&mut g);
    let command = choose(&g, "stone_1");
    apply(&mut g, command);
    until(&mut g, |g| g.state.lifecycle.is_empty());
    assert_eq!(g.state.players[0].inventory.get(&Good::Stone), Some(&3));
    assert!(g.miner_stone_claims(source).is_empty());
}

#[test]
fn g_miner_pending_receipt_rejects_source_loss_and_changed_accumulation_atomically() {
    for stale_source in [true, false] {
        let mut g = fixture(false);
        use_day(&mut g, 0);
        enter_return(&mut g);
        let c = choose(&g, "stone_1");
        apply(&mut g, c);
        until(&mut g, |g| {
            g.state.lifecycle.front().is_some_and(|step| {
                step.event.boundary.is_none()
                    && matches!(
                        step.effect,
                        rounds::LifecycleEffect::ReceiveActionSpaceGoods { .. }
                    )
            })
        });
        if stale_source {
            let active = g
                .state
                .card_table
                .activation(CardId::Miner)
                .unwrap()
                .event_id;
            let event = g.allocate_id().unwrap();
            g.state
                .card_table
                .deactivate_occupation(0, CardId::Miner, active, event)
                .unwrap();
        } else {
            g.state
                .spaces
                .iter_mut()
                .find(|s| s.id == "stone_1")
                .unwrap()
                .accumulation
                .insert(Good::Stone, 4);
        }
        let before = g.clone();
        assert!(g.apply("stale-miner-body", Command::Advance).is_err());
        assert_eq!(g, before);
    }
}
fn progress(g: &mut Game) {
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
        g.legal_actions().into_iter().find(|c|matches!(c,Command::Place{space,..} if ["forest","clay_pit","reed_bank","fishing","grain_seeds","p5_wood_4","p5_clay_3","p5_reed_stone_wood"].contains(&space.as_str()))).unwrap_or_else(||g.recommend().unwrap())
    };
    apply(g, command);
}
fn normal_until(g: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..1800 {
        if ready(g) {
            return;
        }
        assert!(g.state.round <= 6);
        progress(g);
    }
    panic!("bounded first five rounds");
}
#[test]
fn g_miner_normal_eg_day_labourer_to_actual_return_home_save_and_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..3000)
        .find(|&seed| {
            shuffled_round_order(seed)[4] == "stone_1"
                && setup::deal_cards_from_pool(seed, &decks, None)
                    .unwrap()
                    .hands[0]
                    .contains(&CardId::Miner)
        })
        .unwrap();
    let mut g = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut g,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    normal_until(&mut g, |g| {
        g.legal_actions().contains(&Command::ChooseCard {
            player: 0,
            card: CardId::Miner,
            cost: CostChoice::Resources,
        })
    });
    apply(
        &mut g,
        Command::ChooseCard {
            player: 0,
            card: CardId::Miner,
            cost: CostChoice::Resources,
        },
    );
    normal_until(&mut g, |g| {
        g.state.round == 5
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut g,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    normal_until(&mut g, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Miner))
    });
    assert_eq!(
        g.timing_observation().unwrap().operation.target,
        "return-home-phase"
    );
    let command = choose(&g, "stone_1");
    let before = g.state.clone();
    let accepted = g.apply("normal-miner-choice", command.clone()).unwrap();
    let once = g.clone();
    assert_eq!(
        g.apply("normal-miner-choice", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(g, once);
    let mut undo_trial = g.clone();
    apply(&mut undo_trial, Command::Undo { player: 0 });
    assert_eq!(undo_trial.state, before);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&g).unwrap()).unwrap();
    for game in [&mut g, &mut saved] {
        normal_until(game, |g| {
            g.state.round == 6
                && g.state.current_player == Some(0)
                && g.state.pending.is_none()
                && g.state.lifecycle.is_empty()
        });
    }
    assert_eq!(g, saved);
    g.validate().unwrap();
    assert!(
        g.record().replay().unwrap().game().state == g.state,
        "public replay must preserve the actual Miner receipt"
    );
    assert!(g.state.lifecycle_trace.iter().any(|e|matches!(&e.result,Some(LifecycleResult::CardActionSpaceReceipt{claim:Some(_),goods,..}) if goods.get(&Good::Stone)==Some(&1))));
}
#[test]
fn g_miner_other_players_and_later_activation_do_not_create_claims() {
    let mut g = fixture(false);
    g.state.current_player = Some(1);
    apply(
        &mut g,
        Command::Place {
            player: 1,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    until(&mut g, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    let source = occupation_sources::RuleSource::Physical {
        source: g
            .state
            .card_table
            .physical_rule_source(0, CardId::Miner)
            .unwrap(),
    };
    assert!(g.miner_stone_claims(source).is_empty());
    let mut g = fixture(false);
    use_day(&mut g, 0);
    g.state.card_table =
        CardTable::new([vec![CardId::Miner], vec![], vec![], vec![], vec![]]).unwrap();
    let round = g.state.round;
    activate(&mut g, 0, CardId::Miner, round);
    let source = occupation_sources::RuleSource::Physical {
        source: g
            .state
            .card_table
            .physical_rule_source(0, CardId::Miner)
            .unwrap(),
    };
    assert!(g.miner_stone_claims(source).is_empty());
}
