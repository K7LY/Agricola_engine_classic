use super::*;
#[test]
fn cz_governor_is_a_normal_one_player_occupation() {
    let id = CardId::try_from(107001).unwrap();
    let definition = cards::card(id).expect("Governor must execute");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(1));
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("governor-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn progress(game: &mut Game) {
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
#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_000 {
        if stop(game) {
            return;
        }
        progress(game);
    }
    panic!(
        "Governor continuation: round {}, phase {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|p| p.stage)
    );
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}
fn finish(game: &mut Game) {
    until(game, settled);
}
fn activate(game: &mut Game, player: usize, card: CardId) -> u64 {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &goods(&[
                (Good::Food, 30),
                (Good::Wood, 30),
                (Good::Clay, 30),
                (Good::Reed, 30),
                (Good::Stone, 30),
            ]),
            CostChoice::Resources,
            game.card_play_conditions(player, Some(0)),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(player);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    event
}
fn fixture(pile: Vec<CardId>, old: Vec<CardId>) -> Game {
    let mut hand = old.clone();
    hand.push(CardId::Governor);
    fixture_for(
        pile,
        [hand, vec![], vec![], vec![], vec![]],
        old.into_iter().map(|card| (0, card)).collect(),
    )
}
fn fixture_for(
    pile: Vec<CardId>,
    hands: [Vec<CardId>; PLAYER_COUNT],
    active: Vec<(usize, CardId)>,
) -> Game {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::from_deal(setup::DealtCards {
        hands,
        remaining_occupations: pile,
    })
    .unwrap();
    for (player, card) in active {
        activate(&mut game, player, card);
    }
    game
}
fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("invalid-governor", command).is_err());
    assert_eq!(
        *game, before,
        "rejected command must not change any card zone"
    );
}
fn choose_keep(game: &mut Game, positions: Vec<u8>) {
    apply(
        game,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Keep { positions },
        },
    );
}
fn child(position: u8) -> Command {
    Command::ChooseGovernor {
        player: 0,
        choice: governor::GovernorChoice::Play {
            position,
            cost: CostChoice::Resources,
        },
    }
}
fn draw(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    for _ in 0..50 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
        {
            break;
        }
        progress(game);
    }
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Governor,
            cost: CostChoice::Resources,
        },
    );
    for _ in 0..100 {
        if game.governor_keep_choices().is_some() {
            return;
        }
        progress(game);
    }
    panic!("bounded Governor draw");
}
fn keep(game: &mut Game, positions: Vec<u8>) {
    apply(
        game,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Keep { positions },
        },
    );
    for _ in 0..100 {
        if game.state.lifecycle.is_empty() {
            return;
        }
        progress(game);
    }
    panic!("bounded Governor selection");
}
#[test]
fn cz_governor_preserves_the_actual_top_four_and_owner_only_private_view() {
    let pile = vec![
        CardId::Woodcutter,
        CardId::Lover,
        CardId::Chief,
        CardId::Academic,
        CardId::Patron,
    ];
    let mut game = fixture(pile.clone(), vec![]);
    draw(&mut game);
    assert_eq!(game.state.card_table.occupation_pile(), &pile[4..]);
    assert_eq!(
        game.observe(0).unwrap().governor.unwrap().cards,
        Some(pile[..4].to_vec())
    );
    for viewer in 1..PLAYER_COUNT {
        let observation = game.observe(viewer).unwrap();
        assert_eq!(observation.governor.as_ref().unwrap().cards, None);
        let public = serde_json::to_string(&observation).unwrap();
        for card in &pile {
            assert!(!public.contains(&format!("\"{}\"", card.source_id())));
        }
        assert!(observation.legal_actions.is_empty());
        assert_eq!(
            game.observe_bot(viewer).unwrap().governor.unwrap().cards,
            None
        );
        assert_eq!(
            game.observe_state_only(viewer)
                .unwrap()
                .governor
                .unwrap()
                .cards,
            None
        );
    }
    assert!(
        game.undo.is_none(),
        "private draw closes the old checkpoint"
    );
    for positions in [vec![0, 0], vec![1, 0], vec![0, 4], vec![0], vec![0, 1, 2]] {
        let before = game.clone();
        assert!(
            game.apply(
                "bad-private",
                Command::ChooseGovernor {
                    player: 0,
                    choice: governor::GovernorChoice::Keep { positions }
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
    keep(&mut game, vec![0, 1]);
    assert_eq!(
        game.observe(0).unwrap().governor.unwrap().cards,
        Some(pile[..2].to_vec())
    );
    for viewer in 1..PLAYER_COUNT {
        let observation = game.observe(viewer).unwrap();
        assert_eq!(observation.governor.as_ref().unwrap().count, 2);
        assert_eq!(observation.governor.as_ref().unwrap().cards, None);
        assert_eq!(observation.cards.hand_counts[0], 2);
        let public = serde_json::to_string(&observation).unwrap();
        for card in &pile {
            assert!(!public.contains(&format!("\"{}\"", card.source_id())));
        }
    }
    let hand = game.state.card_table.hand(0).unwrap();
    assert!(hand.contains(&pile[0]) && hand.contains(&pile[1]));
    assert!(!hand.contains(&pile[2]) && !hand.contains(&pile[3]));
    game.state.card_table.validate().unwrap();
    assert!(
        !game.legal_actions().contains(&Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Play {
                position: 1,
                cost: CostChoice::Resources
            }
        }),
        "Lover's printed Food4 remains due"
    );
    let before = game.clone();
    assert!(
        game.apply(
            "foreign-private",
            Command::ChooseGovernor {
                player: 1,
                choice: governor::GovernorChoice::Play {
                    position: 0,
                    cost: CostChoice::Resources
                }
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
}
#[test]
fn cz_governor_child_uses_ordinary_after_but_excludes_student_and_can_keep_both() {
    let mut game = fixture(
        vec![
            CardId::Woodcutter,
            CardId::Academic,
            CardId::Chief,
            CardId::Lover,
        ],
        vec![CardId::PerpetualStudent, CardId::Patron],
    );
    draw(&mut game);
    keep(&mut game, vec![0, 1]);
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|c| matches!(c, Command::ChooseRandomOccupation { .. }))
    );
    let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(saved, game);
    apply(
        &mut game,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Play {
                position: 0,
                cost: CostChoice::Resources,
            },
        },
    );
    for _ in 0..180 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        progress(&mut game);
    }
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Academic)
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food + 2,
        "Patron reacts once to the child, Student never receives Food3"
    );
    let mut declined = fixture(vec![CardId::Woodcutter, CardId::Academic], vec![]);
    draw(&mut declined);
    keep(&mut declined, vec![0, 1]);
    apply(&mut declined, Command::FinishAction { player: 0 });
    for _ in 0..80 {
        if declined.state.pending.is_none() && declined.state.lifecycle.is_empty() {
            break;
        }
        progress(&mut declined);
    }
    assert!(
        declined
            .state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert!(
        declined
            .state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Academic)
    );
}
#[test]
fn cz_governor_short_pile_keeps_the_existing_prefix_without_redrawing() {
    for length in 0..=3 {
        let pile = vec![CardId::Woodcutter, CardId::Academic, CardId::Chief][..length].to_vec();
        let mut game = fixture(pile.clone(), vec![]);
        draw(&mut game);
        assert_eq!(game.state.card_table.occupation_draw().unwrap().cards, pile);
        keep(&mut game, (0..length.min(2) as u8).collect());
        assert!(game.state.card_table.occupation_pile().is_empty());
        game.state.card_table.validate().unwrap();
    }
}
#[test]
fn cz_governor_keep_body_rechecks_source_and_pending_without_partial_zone_moves() {
    let mut game = fixture(vec![CardId::Woodcutter, CardId::Academic], vec![]);
    draw(&mut game);
    let draw = game.state.card_table.occupation_draw().unwrap().clone();
    let mut lost = game.clone();
    lost.state.pending = None;
    let before = lost.clone();
    assert!(
        lost.commit_governor_keep(0, draw.activation_event_id, draw.draw_event_id, vec![0, 1])
            .is_err()
    );
    assert_eq!(lost, before, "lost parent must not move cards first");
    let mut inactive = game.clone();
    inactive
        .state
        .card_table
        .deactivate_occupation(0, CardId::Governor, draw.activation_event_id, 991)
        .unwrap();
    let before = inactive.clone();
    assert!(
        inactive
            .commit_governor_keep(0, draw.activation_event_id, draw.draw_event_id, vec![0, 1])
            .is_err()
    );
    assert_eq!(inactive, before);
}
#[test]
fn cz_governor_direct_child_card_command_is_recorded_as_a_private_position() {
    let mut game = fixture(vec![CardId::Woodcutter, CardId::Academic], vec![]);
    draw(&mut game);
    keep(&mut game, vec![0, 1]);
    let decision = game
        .record_decision(&Command::ChooseCard {
            player: 0,
            card: CardId::Woodcutter,
            cost: CostChoice::Resources,
        })
        .unwrap();
    assert!(matches!(
        decision,
        Some(RecordDecision::ChooseGovernor {
            choice: governor::GovernorChoiceWithCost::Play { position: 0, .. },
            ..
        })
    ));
}
#[test]
fn cz_governor_normal_e_cz_deal_save_retry_undo_and_private_public_record() {
    let decks = vec![Deck::E, Deck::Cz];
    let mut game = (0..1_000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, decks.clone()).unwrap();
            (game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Governor)
                && game
                    .state
                    .card_table
                    .occupation_pile()
                    .iter()
                    .take(2)
                    .any(|&card| {
                        cards::card(card).is_ok_and(|definition| {
                            definition.additional_play_cost.is_empty()
                                && definition.prerequisite == cards::Prerequisite::None
                                && cards::on_play(card, 1).is_ok_and(|effects| effects.is_empty())
                        })
                    }))
            .then_some(game)
        })
        .expect("bounded real E+Cz hand with Governor and an executable kept child");
    let pile = game.state.card_table.occupation_pile().to_vec();
    let random = game.state.card_random;
    let round_order = game.round_order.clone();
    draw(&mut game);
    assert_eq!(game.state.card_table.occupation_pile(), &pile[4..]);
    assert_eq!(game.state.card_random, random);
    assert_eq!(game.round_order, round_order);
    game.validate().unwrap();
    assert!(
        game.apply("undo-private-reveal", Command::Undo { player: 0 })
            .is_err()
    );
    let drawn = game
        .state
        .card_table
        .occupation_draw()
        .unwrap()
        .cards
        .clone();
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::ChooseGovernor {
        player: 0,
        choice: governor::GovernorChoice::Keep {
            positions: vec![0, 1],
        },
    };
    let transition = game.apply("normal-private-keep", command.clone()).unwrap();
    restored
        .apply("normal-private-keep", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-private-keep", command).unwrap(),
        transition
    );
    assert_eq!(game, once);
    assert_eq!(game, restored);
    for _ in 0..100 {
        if game.state.lifecycle.is_empty() {
            break;
        }
        progress(&mut game);
    }
    let child = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::ChooseGovernor {
                    choice: governor::GovernorChoice::Play { .. },
                    ..
                }
            )
        })
        .expect("normal kept pair offers an executable child");
    let Command::ChooseGovernor {
        choice: governor::GovernorChoice::Play { position, .. },
        ..
    } = &child
    else {
        unreachable!()
    };
    let played = drawn[usize::from(*position)];
    apply(&mut game, child);
    for _ in 0..120 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        progress(&mut game);
    }
    game.validate().unwrap();
    let record = game.record();
    let public = serde_json::to_string(&record).unwrap();
    for card in drawn.iter().filter(|&&card| card != played) {
        assert!(
            !public.contains(&card.source_id().to_string()),
            "unplayed kept and rejected identities stay private"
        );
    }
    let replay = record.replay().unwrap();
    assert_eq!(replay.record(), record);
    assert_eq!(replay.game().state, game.state);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        assert!(
            replay.observe(viewer).unwrap() == live,
            "viewer {viewer}: replayed gameplay observation differs after removing human Undo affordances"
        );
    }
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(
        game.state.card_table.occupation_draw().unwrap().cards,
        drawn
    );
    game.validate().unwrap();
    for value in [
        serde_json::json!({"type":"choose_governor","player":0,"choice":{"kind":"keep","positions":[0,1],"cards":["107001"]}}),
        serde_json::json!({"type":"choose_governor","player":0,"choice":{"kind":"play","position":0,"cost":{"kind":"resources"}},"secret":1}),
    ] {
        assert!(serde_json::from_value::<Command>(value.clone()).is_err());
        assert!(serde_json::from_value::<RecordDecision>(value).is_err());
    }
}
#[test]
fn cz_governor_therapist_can_replace_only_with_the_other_kept_card() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::from_deal(setup::DealtCards {
        hands: [
            vec![CardId::Governor, CardId::Cook],
            vec![CardId::Therapist],
            vec![],
            vec![],
            vec![],
        ],
        remaining_occupations: vec![
            CardId::Woodcutter,
            CardId::Academic,
            CardId::Chief,
            CardId::Lover,
        ],
    })
    .unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            1,
            CardId::Therapist,
            &game.state.players[1].inventory,
            CostChoice::Resources,
            game.card_play_conditions(1, Some(0)),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    draw(&mut game);
    keep(&mut game, vec![0, 1]);
    apply(
        &mut game,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Play {
                position: 0,
                cost: CostChoice::Resources,
            },
        },
    );
    let key = (0..100)
        .find_map(|_| {
            let key = game.timing_observation().and_then(|t| {
                t.choices
                    .iter()
                    .find(|c| c.source_card == CardId::Therapist)
                    .map(|c| c.key)
            });
            if key.is_none() {
                progress(&mut game);
            }
            key
        })
        .expect("child has an independent Therapist before window");
    apply(&mut game, Command::ChooseEffect { player: 1, key });
    for _ in 0..100 {
        if game.occupation_replacement_waiting().is_some() {
            break;
        }
        progress(&mut game);
    }
    assert_eq!(
        game.legal_actions(),
        vec![Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Play {
                position: 1,
                cost: CostChoice::Resources
            }
        }]
    );
    let before = game.clone();
    assert!(
        game.apply(
            "outside-kept-pair",
            Command::ChooseCard {
                player: 0,
                card: CardId::Cook,
                cost: CostChoice::Resources
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    apply(
        &mut game,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Play {
                position: 1,
                cost: CostChoice::Resources,
            },
        },
    );
    for _ in 0..180 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        progress(&mut game);
    }
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Academic)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Cook)
    );
}
#[test]
fn cz_governor_setup_pile_is_ordered_undealt_and_includes_unsupported_physical_cards() {
    let dealt =
        setup::deal_cards_from_pool(50, &[Deck::E, Deck::Cz, Deck::G, Deck::Wa], None).unwrap();
    let hands = dealt.hands.clone();
    let pile = dealt.remaining_occupations.clone();
    let table = CardTable::from_deal(dealt).unwrap();
    assert_eq!(table.occupation_pile(), pile);
    let dealt_set: BTreeSet<_> = hands.iter().flatten().copied().collect();
    assert!(pile.iter().all(|card| !dealt_set.contains(card)));
    let physical: BTreeSet<_> = pile
        .iter()
        .copied()
        .chain(
            hands
                .into_iter()
                .flatten()
                .filter(|&c| cards::metadata(c).kind == cards::CardKind::Occupation),
        )
        .collect();
    let expected: BTreeSet<_> = cards::all_metadata()
        .iter()
        .filter(|m| {
            m.kind == cards::CardKind::Occupation
                && m.deck
                    .is_some_and(|d| [Deck::E, Deck::Cz, Deck::G, Deck::Wa].contains(&d))
                && m.min_players.is_none_or(|n| n <= 5)
        })
        .map(|m| m.id)
        .collect();
    assert_eq!(physical, expected);
    assert!(
        pile.iter().any(|&card| cards::card(card).is_err()),
        "unsupported physical occupations remain in the deck"
    );
    let mut wire = serde_json::to_value(&table).unwrap();
    wire["occupation_pile"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::to_value(pile[0]).unwrap());
    assert!(serde_json::from_value::<CardTable>(wire).is_err());
}

fn governor_draw_body(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Governor,
            cost: CostChoice::Resources,
        },
    );
    until(game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::DrawGovernorOccupations { .. }
                )
        })
    });
}

#[test]
fn cz_governor_draw_body_rechecks_active_source_parent_and_exact_top_without_revealing_first() {
    let pile = vec![
        CardId::Woodcutter,
        CardId::Academic,
        CardId::Chief,
        CardId::Lover,
        CardId::Patron,
    ];
    let mut queued = fixture(pile.clone(), vec![]);
    governor_draw_body(&mut queued);
    assert_eq!(queued.state.card_table.occupation_pile(), pile);
    assert!(queued.state.card_table.occupation_draw().is_none());
    for viewer in 1..PLAYER_COUNT {
        let public = serde_json::to_string(&queued.observe(viewer).unwrap()).unwrap();
        for card in &pile {
            assert!(!public.contains(&format!("\"{}\"", card.source_id())));
        }
    }
    for fault in 0..9 {
        let mut stale = queued.clone();
        match fault {
            0 => stale.state.pending = None,
            1 => stale.state.pending.as_mut().unwrap().card_event_id = Some(999_999),
            2 => {
                let activation = stale
                    .state
                    .card_table
                    .activation(CardId::Governor)
                    .unwrap()
                    .event_id;
                let cause = stale.allocate_id().unwrap();
                stale
                    .state
                    .card_table
                    .deactivate_occupation(0, CardId::Governor, activation, cause)
                    .unwrap();
            }
            3..=5 => {
                let rounds::LifecycleEffect::DrawGovernorOccupations {
                    player,
                    activation,
                    cards,
                } = &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                match fault {
                    3 => *player = 1,
                    4 => *activation += 10_000,
                    _ => cards.swap(0, 1),
                }
            }
            6 => stale.state.pending.as_mut().unwrap().player = 1,
            7 => stale.state.pending.as_mut().unwrap().stage = Stage::CardBody,
            8 => stale.state.pending.as_mut().unwrap().card_result = None,
            _ => unreachable!(),
        }
        reject(&mut stale, Command::Advance);
    }
    let random = queued.state.card_random;
    apply(&mut queued, Command::Advance);
    assert_eq!(queued.state.card_random, random);
    assert_eq!(
        queued.state.card_table.occupation_draw().unwrap().cards,
        pile[..4]
    );
    assert_eq!(queued.state.card_table.occupation_pile(), &pile[4..]);
    queued.state.card_table.validate().unwrap();
}

#[test]
fn cz_governor_keep_selection_and_queued_body_recheck_source_draw_and_parent_atomically() {
    let mut offered = fixture(
        vec![
            CardId::Woodcutter,
            CardId::Academic,
            CardId::Chief,
            CardId::Lover,
        ],
        vec![],
    );
    draw(&mut offered);
    let mut inactive = offered.clone();
    let activation = inactive
        .state
        .card_table
        .activation(CardId::Governor)
        .unwrap()
        .event_id;
    let cause = inactive.allocate_id().unwrap();
    inactive
        .state
        .card_table
        .deactivate_occupation(0, CardId::Governor, activation, cause)
        .unwrap();
    assert!(
        inactive
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Governor)
    );
    assert!(inactive.governor_keep_choices().unwrap().is_empty());
    reject(
        &mut inactive,
        Command::ChooseGovernor {
            player: 0,
            choice: governor::GovernorChoice::Keep {
                positions: vec![0, 1],
            },
        },
    );
    reject(
        &mut offered,
        Command::ChooseGovernor {
            player: 1,
            choice: governor::GovernorChoice::Keep {
                positions: vec![0, 1],
            },
        },
    );
    choose_keep(&mut offered, vec![0, 1]);
    until(&mut offered, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::KeepGovernorOccupations { .. }
                )
        })
    });
    for fault in 0..9 {
        let mut stale = offered.clone();
        match fault {
            0 => stale.state.pending = None,
            1 => stale.state.pending.as_mut().unwrap().card_event_id = Some(999_999),
            2 => {
                let activation = stale
                    .state
                    .card_table
                    .activation(CardId::Governor)
                    .unwrap()
                    .event_id;
                let cause = stale.allocate_id().unwrap();
                stale
                    .state
                    .card_table
                    .deactivate_occupation(0, CardId::Governor, activation, cause)
                    .unwrap();
            }
            3..=6 => {
                let rounds::LifecycleEffect::KeepGovernorOccupations {
                    player,
                    activation,
                    draw_event_id,
                    positions,
                } = &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                match fault {
                    3 => *player = 1,
                    4 => *activation += 10_000,
                    5 => *draw_event_id += 10_000,
                    _ => *positions = vec![0, 0],
                }
            }
            7 => stale.state.pending.as_mut().unwrap().stage = Stage::CardBody,
            8 => stale.state.pending.as_mut().unwrap().card_result = None,
            _ => unreachable!(),
        }
        reject(&mut stale, Command::Advance);
    }
    apply(&mut offered, Command::Advance);
    offered.state.card_table.validate().unwrap();
    let wire = serde_json::to_value(&offered.state.card_table).unwrap();
    assert!(wire["occupation_draw"].is_null());
    let discarded: Vec<CardId> = serde_json::from_value(wire["discarded"].clone()).unwrap();
    assert_eq!(
        discarded.into_iter().collect::<BTreeSet<_>>(),
        [CardId::Chief, CardId::Lover].into_iter().collect()
    );
    assert_eq!(
        offered.state.card_table.hand(0).unwrap(),
        &[CardId::Woodcutter, CardId::Academic].into_iter().collect()
    );
}

#[test]
fn cz_governor_keep_and_child_undo_preserve_the_already_seen_candidates() {
    let pile = vec![
        CardId::Woodcutter,
        CardId::Academic,
        CardId::Chief,
        CardId::Lover,
        CardId::Patron,
    ];
    let mut game = fixture(pile.clone(), vec![]);
    draw(&mut game);
    reject(&mut game, Command::Undo { player: 0 });
    keep(&mut game, vec![0, 1]);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(
        game.observe(0).unwrap().governor.unwrap().cards,
        Some(pile[..4].to_vec())
    );
    assert_eq!(game.state.card_table.occupation_pile(), &pile[4..]);
    reject(&mut game, Command::Undo { player: 0 });
    keep(&mut game, vec![0, 1]);
    apply(&mut game, child(0));
    finish(&mut game);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(
        game.observe(0).unwrap().governor.unwrap().cards,
        Some(pile[..4].to_vec())
    );
    assert_eq!(game.state.card_table.occupation_pile(), &pile[4..]);
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    assert_eq!(game.observe(1).unwrap().governor.unwrap().cards, None);
    game.state.card_table.validate().unwrap();
}

#[test]
fn cz_governor_free_child_pays_chiefs_printed_food_and_has_ordinary_card_boundaries() {
    let mut game = fixture(vec![CardId::Chief, CardId::Lover], vec![]);
    draw(&mut game);
    keep(&mut game, vec![0, 1]);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert!(game.legal_actions().contains(&child(0)));
    assert!(!game.legal_actions().contains(&child(1)));
    reject(&mut game, child(1));
    apply(&mut game, child(0));
    finish(&mut game);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    let entries: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| {
            event
                .card
                .as_ref()
                .is_some_and(|card| card.card == CardId::Chief)
        })
        .collect();
    assert!(entries.iter().any(|event| event.stage == Stage::CardBefore));
    assert!(entries.iter().any(|event| event.stage == Stage::CardAfter));
    let body = entries
        .iter()
        .find(|event| event.stage == Stage::CardBody)
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(body.payment, goods(&[(Good::Food, 2)]));
    assert!(body.school_replacement.is_none());
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Lover)
    );
}

#[test]
fn cz_governor_nested_schoolhouse_parent_fee_does_not_become_the_free_child_fee() {
    let mut game = fixture(
        vec![CardId::Woodcutter, CardId::Academic],
        vec![CardId::Schoolhouse],
    );
    game.state.players[0].inventory.insert(Good::Food, 5);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::UseSchoolhouse { player: 0 })
    });
    apply(&mut game, Command::UseSchoolhouse { player: 0 });
    let governor = Command::ChooseCard {
        player: 0,
        card: CardId::Governor,
        cost: CostChoice::Resources,
    };
    until(&mut game, |game| game.legal_actions().contains(&governor));
    apply(&mut game, governor);
    until(&mut game, |game| game.governor_keep_choices().is_some());
    keep(&mut game, vec![0, 1]);
    apply(&mut game, child(0));
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    let body = |card| {
        game.state
            .trace
            .iter()
            .find(|event| {
                event.stage == Stage::CardBody
                    && event.card.as_ref().is_some_and(|play| play.card == card)
            })
            .unwrap()
            .card
            .as_ref()
            .unwrap()
    };
    assert_eq!(body(CardId::Governor).payment, goods(&[(Good::Food, 1)]));
    assert!(body(CardId::Governor).school_replacement.is_some());
    assert!(body(CardId::Woodcutter).payment.is_empty());
    assert!(body(CardId::Woodcutter).school_replacement.is_none());
}

#[test]
fn cz_governor_child_reactivates_foreign_educator_after_its_actual_card_body() {
    let mut game = fixture_for(
        vec![CardId::Woodcutter, CardId::Academic],
        [
            vec![CardId::Governor],
            vec![CardId::Educator, CardId::Cook],
            vec![],
            vec![],
            vec![],
        ],
        vec![(1, CardId::Educator)],
    );
    game.state.players[1].inventory.insert(Good::Food, 10);
    draw(&mut game);
    keep(&mut game, vec![0, 1]);
    apply(&mut game, child(0));
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Educator)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 1);
    assert_eq!(timing.boundary, Boundary::After);
    assert_eq!(timing.operation.target, "card-play");
    let played = game
        .state
        .trace
        .iter()
        .rev()
        .find(|event| event.stage == Stage::CardBody)
        .unwrap();
    assert_eq!(played.card.as_ref().unwrap().card, CardId::Woodcutter);
    assert_eq!(
        played.operation.as_ref().unwrap().event_id,
        timing.operation.event_id
    );
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Educator)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 1, key });
    let cook = Command::ChooseCard {
        player: 1,
        card: CardId::Cook,
        cost: CostChoice::Resources,
    };
    until(&mut game, |game| game.legal_actions().contains(&cook));
    apply(&mut game, cook);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Cook)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
}

#[test]
fn cz_governor_public_cost_reference_is_semantic_for_positional_and_direct_child_commands() {
    let mut game = fixture_for(
        vec![CardId::Woodcutter, CardId::Academic],
        [
            vec![CardId::Governor],
            vec![CardId::TeacherOfNations],
            vec![],
            vec![],
            vec![],
        ],
        vec![(1, CardId::TeacherOfNations)],
    );
    draw(&mut game);
    keep(&mut game, vec![0, 1]);
    let source = game
        .state
        .card_table
        .successful_plays()
        .find(|play| play.card == CardId::TeacherOfNations)
        .unwrap();
    let cost = CostChoice::OccupationFeeDiscount {
        source: game
            .state
            .card_table
            .rule_source(source.owner, source.card)
            .unwrap(),
    };
    let proposed = Command::ChooseGovernor {
        player: 0,
        choice: governor::GovernorChoice::Play {
            position: 0,
            cost: cost.clone(),
        },
    };
    let direct = Command::ChooseCard {
        player: 0,
        card: CardId::Woodcutter,
        cost,
    };
    let decision = game.record_decision(&proposed).unwrap().unwrap();
    assert_eq!(
        game.record_decision(&direct).unwrap(),
        Some(decision.clone())
    );
    let wire = serde_json::to_value(&decision).unwrap();
    assert_eq!(
        wire,
        serde_json::json!({"type":"choose_governor","player":0,"choice":{"kind":"play","position":0,"cost":{"kind":"occupation_fee_discount","source":{"kind":"physical","source":{"card":"107004","owner":1,"round":1}}}}})
    );
    assert!(!wire.to_string().contains("event_id"));
    assert_eq!(decision.resolve(&game).unwrap(), proposed);
    reject(&mut game, proposed);
    let teacher_food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    assert!(game.legal_actions().contains(&child(0)));
    assert!(game.legal_actions().iter().all(|command| !matches!(
        command,
        Command::ChooseGovernor {
            choice: governor::GovernorChoice::Play {
                cost: CostChoice::OccupationFeeDiscount { .. },
                ..
            },
            ..
        }
    )));
    apply(&mut game, child(0));
    finish(&mut game);
    assert_eq!(
        game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        teacher_food
    );
    assert!(!game.state.lifecycle_trace.iter().any(|event| matches!(
        event.result,
        Some(LifecycleResult::ImmediateCardReceipt {
            card: CardId::TeacherOfNations,
            ..
        })
    )));
}

#[test]
fn cz_governor_child_body_rechecks_its_draw_fact_and_suspended_successful_parent() {
    let mut queued = fixture(vec![CardId::Woodcutter, CardId::Academic], vec![]);
    draw(&mut queued);
    keep(&mut queued, vec![0, 1]);
    apply(&mut queued, child(0));
    until(&mut queued, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardBody)
    });
    for fault in 0..5 {
        let mut stale = queued.clone();
        match fault {
            0 => {
                let activation = stale
                    .state
                    .card_table
                    .activation(CardId::Governor)
                    .unwrap()
                    .event_id;
                let cause = stale.allocate_id().unwrap();
                stale
                    .state
                    .card_table
                    .deactivate_occupation(0, CardId::Governor, activation, cause)
                    .unwrap();
            }
            1 => stale.state.pending.as_mut().unwrap().suspended_pending = None,
            2 => {
                stale
                    .state
                    .pending
                    .as_mut()
                    .unwrap()
                    .suspended_pending
                    .as_mut()
                    .unwrap()
                    .card_event_id = Some(999_999)
            }
            3 => stale.state.lifecycle_trace.retain(|event| {
                !matches!(event.result, Some(LifecycleResult::GovernorDraw { .. }))
            }),
            4 => {
                let Some(cards::GrantedAction::GovernorOccupations { draw_event_id, .. }) = stale
                    .state
                    .pending
                    .as_mut()
                    .unwrap()
                    .granted_action
                    .as_mut()
                else {
                    unreachable!()
                };
                *draw_event_id += 10_000;
            }
            _ => unreachable!(),
        }
        reject(&mut stale, Command::Advance);
    }
}

#[test]
fn cz_governor_actual_snitch_child_can_turn_its_completed_grant_source_face_down() {
    let mut game = fixture_for(
        vec![CardId::Snitch, CardId::Academic],
        [
            vec![CardId::Governor],
            vec![CardId::Educator, CardId::Cook],
            vec![],
            vec![],
            vec![],
        ],
        vec![(1, CardId::Educator)],
    );
    game.state.players[1].inventory.insert(Good::Food, 20);
    draw(&mut game);
    keep(&mut game, vec![0, 1]);
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(&mut game, child(0));
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Snitch)
        })
    });
    let snitch_activation = game
        .state
        .card_table
        .activation(CardId::Snitch)
        .unwrap()
        .event_id;
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Snitch)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::DeactivateOccupation {
                card: CardId::Governor,
                goods: goods(&[(Good::Food, 5)]),
            },
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Educator)
        })
    });
    assert!(!game.state.card_table.effect_is_active(CardId::Governor));
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 1);
    assert_eq!(timing.boundary, Boundary::After);
    assert_eq!(
        timing.operation.event_id, snitch_activation,
        "Educator reacts in the same Snitch After window"
    );
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Educator)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 1, key });
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.player == 1 && pending.stage == Stage::ActionChoice)
    });
    let cook = Command::ChooseCard {
        player: 1,
        card: CardId::Cook,
        cost: CostChoice::Resources,
    };
    assert!(
        game.legal_actions().contains(&cook),
        "the successful Governor child must not invalidate Educator's later occupation"
    );
    apply(&mut game, cook);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Cook)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Governor)
    );
    assert!(!game.state.card_table.effect_is_active(CardId::Governor));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Snitch)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Academic)
    );
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(food + 5))
    );
    assert_eq!(game.state.current_player, Some(1));
    game.state.card_table.validate().unwrap();
}
