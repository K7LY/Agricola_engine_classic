use super::*;

#[test]
fn cz_snitch_is_a_normal_one_player_occupation() {
    let id = CardId::try_from(107010).unwrap();
    let card = cards::card(id).expect("Snitch must execute");
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(1));
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("cz-snitch-{}", game.ledger.len()), command)
        .unwrap();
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
fn activate(game: &mut Game, player: usize, card: CardId) -> u64 {
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            game.card_play_conditions(player, Some(0)),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(ready, event).unwrap();
    event
}
fn fixture() -> Game {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Academic, CardId::Snitch, CardId::GoosePond],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::Academic);
    game
}
fn offer(game: &mut Game) -> Option<BoundaryKey> {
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
            card: CardId::Snitch,
            cost: CostChoice::Resources,
        },
    );
    for _ in 0..100 {
        if let Some(key) = game.timing_observation().and_then(|t| {
            t.choices
                .into_iter()
                .find(|c| c.source_card == CardId::Snitch)
                .map(|c| c.key)
        }) {
            return Some(key);
        }
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return None;
        }
        progress(game);
    }
    panic!("bounded Snitch continuation");
}
#[test]
fn cz_snitch_offers_its_other_public_occupation_after_successful_play() {
    let mut game = fixture();
    assert!(
        offer(&mut game).is_some(),
        "Snitch must offer the active Academic after its own play"
    );
    let mut no_target = fixture();
    let activation = no_target
        .state
        .card_table
        .activation(CardId::Academic)
        .unwrap()
        .event_id;
    let cause = no_target.allocate_id().unwrap();
    no_target
        .state
        .card_table
        .deactivate_occupation(0, CardId::Academic, activation, cause)
        .unwrap();
    assert!(
        offer(&mut no_target).is_none(),
        "face-down occupations cannot become new targets"
    );
}

fn choose(game: &mut Game, key: BoundaryKey, card: CardId, reward: Inventory) {
    apply(
        game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::DeactivateOccupation {
                card,
                goods: reward,
            },
        },
    );
}
fn body(game: &mut Game) {
    for _ in 0..50 {
        if game.state.lifecycle.front().is_some_and(|s| {
            matches!(
                s.effect,
                rounds::LifecycleEffect::DeactivateOccupation { .. }
            ) && s.event.boundary.is_none()
        }) {
            return;
        }
        progress(game);
    }
    panic!("deactivation Body not reached");
}
fn finish(game: &mut Game) {
    for _ in 0..100 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        progress(game);
    }
    panic!("bounded completion");
}
#[test]
fn cz_snitch_face_down_keeps_the_physical_occupation_fee_count_and_removes_its_effect() {
    let mut game = fixture();
    let key = offer(&mut game).unwrap();
    let initial = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    choose(&mut game, key, CardId::Academic, goods(&[(Good::Food, 5)]));
    finish(&mut game);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(initial + 5))
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    assert_eq!(
        game.occupation_fee(0, "p5_occupation_or_family_growth"),
        Some(2)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Academic)
    );
    assert!(
        !game
            .state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Academic)
    );
    assert!(game.state.card_table.has_been_played(CardId::Academic));
    assert_eq!(
        game.card_observation(4).face_down_occupations,
        vec![CardId::Academic]
    );
    game.state.card_table.validate().unwrap();
}
#[test]
fn cz_snitch_rejects_self_foreign_target_and_wrong_reward_atomically() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Academic, CardId::Snitch],
        vec![CardId::Fisherman],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::Academic);
    activate(&mut game, 1, CardId::Fisherman);
    let key = offer(&mut game).unwrap();
    for (card, goods) in [
        (CardId::Snitch, goods(&[(Good::Food, 5)])),
        (CardId::Fisherman, goods(&[(Good::Food, 5)])),
        (CardId::Academic, goods(&[(Good::Food, 6)])),
    ] {
        let before = game.clone();
        assert!(
            game.apply(
                "invalid-snitch",
                Command::ChooseEffectOption {
                    player: 0,
                    key,
                    option: EffectOption::DeactivateOccupation { card, goods }
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
}
#[test]
fn cz_snitch_body_rechecks_target_and_source_and_receipt_overflow() {
    let mut game = fixture();
    let key = offer(&mut game).unwrap();
    choose(&mut game, key, CardId::Academic, goods(&[(Good::Food, 5)]));
    body(&mut game);
    for fault in 0..5 {
        let mut stale = game.clone();
        if fault < 2 {
            let target = if fault == 0 {
                CardId::Academic
            } else {
                CardId::Snitch
            };
            let event = stale.state.card_table.activation(target).unwrap().event_id;
            let cause = stale.allocate_id().unwrap();
            stale
                .state
                .card_table
                .deactivate_occupation(0, target, event, cause)
                .unwrap();
        } else if fault == 2 {
            stale.state.players[0]
                .inventory
                .insert(Good::Food, u32::MAX);
        } else {
            let rounds::LifecycleEffect::DeactivateOccupation {
                source, activation, ..
            } = &mut stale.state.lifecycle.front_mut().unwrap().effect
            else {
                unreachable!()
            };
            if fault == 3 {
                *activation += 10_000;
            } else {
                source.source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        activation_event_id: source.activation_event_id() + 10_000,
                        ..source.source.physical()
                    },
                };
            }
        }
        let before = stale.clone();
        assert!(stale.apply("stale-snitch-body", Command::Advance).is_err());
        assert_eq!(stale, before);
    }
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("snitch-body", Command::Advance).unwrap();
    restored.apply("snitch-body", Command::Advance).unwrap();
    assert_eq!(game, restored);
    let once = game.clone();
    assert_eq!(
        game.apply("snitch-body", Command::Advance).unwrap(),
        receipt
    );
    assert_eq!(game, once);
    assert!(
        matches!(&game.state.lifecycle_trace.last().unwrap().result,Some(rounds::LifecycleResult::AbilityReceipt {from:GoodsSource::GeneralStock,goods,..}) if goods==&crate::goods(&[(Good::Food,5)]))
    );
}
#[test]
fn cz_snitch_cattle_reward_passes_through_real_housing_and_can_be_declined() {
    let mut game = fixture();
    let key = offer(&mut game).unwrap();
    choose(
        &mut game,
        key,
        CardId::Academic,
        goods(&[(Good::Cattle, 1)]),
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&1));
    assert!(!game.state.players[0].housing_pending);
    let mut decline = fixture();
    assert!(offer(&mut decline).is_some());
    finish(&mut decline);
    assert!(decline.state.card_table.effect_is_active(CardId::Academic));
}

fn ordinary_step(game: &mut Game) {
    let resource = game
        .legal_actions()
        .into_iter()
        .find(|command| match command {
            Command::Place { space, .. } => game
                .state
                .spaces
                .iter()
                .any(|s| s.id == *space && (!s.refill.is_empty() || !s.immediate.is_empty())),
            _ => false,
        });
    if let Some(command) = resource {
        apply(game, command);
    } else {
        progress(game);
    }
}
fn turn_zero(game: &mut Game) {
    for _ in 0..500 {
        if game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            return;
        }
        ordinary_step(game);
    }
    panic!("ordinary turn unavailable");
}
#[test]
fn cz_snitch_normal_e_cz_deal_save_retry_undo_and_public_record() {
    let mut game = (0..500)
        .map(|seed| Game::with_decks(seed, 0, vec![Deck::E, Deck::Cz]).unwrap())
        .find(|game| {
            let hand = game.state.card_table.hand(0).unwrap();
            hand.contains(&CardId::Snitch)
                && hand.iter().any(|&card| {
                    card != CardId::Snitch
                        && cards::metadata(card).kind == cards::CardKind::Occupation
                        && cards::card(card).is_ok_and(|definition| {
                            definition.additional_play_cost.is_empty()
                                && definition.play_disposition == cards::PlayDisposition::Keep
                        })
                })
        })
        .expect("bounded real E+Cz deal containing Snitch and an ordinary occupation");
    apply(
        &mut game,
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
        progress(&mut game);
    }
    let original = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseCard { card, .. }
            if *card != CardId::Snitch
                && cards::card(*card).is_ok_and(|definition| {
                    definition.additional_play_cost.is_empty()
                        && definition.play_disposition == cards::PlayDisposition::Keep
                }))
        })
        .unwrap();
    let Command::ChooseCard { card: target, .. } = original.clone() else {
        unreachable!()
    };
    apply(&mut game, original);
    finish(&mut game);
    turn_zero(&mut game);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_occupation_or_family_growth".into(),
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
        progress(&mut game);
    }
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Snitch,
            cost: CostChoice::Resources,
        },
    );
    let key = (0..100)
        .find_map(|_| {
            let key = game.timing_observation().and_then(|t| {
                t.choices
                    .into_iter()
                    .find(|c| c.source_card == CardId::Snitch)
                    .map(|c| c.key)
            });
            if key.is_none() {
                progress(&mut game);
            }
            key
        })
        .expect("bounded ordinary Snitch offer");
    choose(&mut game, key, target, goods(&[(Good::Food, 5)]));
    body(&mut game);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let receipt = game
        .apply("normal-snitch-receipt", Command::Advance)
        .unwrap();
    restored
        .apply("normal-snitch-receipt", Command::Advance)
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-snitch-receipt", Command::Advance)
            .unwrap(),
        receipt
    );
    assert_eq!(game, once);
    assert_eq!(game, restored);
    finish(&mut game);
    game.validate().unwrap();
    let public = game.record();
    let replay = public.replay().unwrap();
    assert_eq!(replay.record(), public);
    assert_eq!(replay.game().state, game.state);
    assert!(!replay.game().state.card_table.effect_is_active(target));
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state.card_table.effect_is_active(target));
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Snitch)
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 1);
    game.validate().unwrap();
}

#[test]
fn cz_snitch_disables_future_receipts_and_refuses_new_reservations_from_the_old_source() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Snitch, CardId::WoodCollector],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::WoodCollector,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
    assert_eq!(game.state.card_table.due(2).unwrap().len(), 1);
    let key = offer(&mut game).unwrap();
    choose(
        &mut game,
        key,
        CardId::WoodCollector,
        goods(&[(Good::Food, 5)]),
    );
    finish(&mut game);
    assert!(game.state.card_table.due(2).unwrap().is_empty());
    let cause = game.allocate_id().unwrap();
    let before = game.state.card_table.clone();
    assert!(
        game.state
            .card_table
            .create_reservations(crate::card_table::ReservationBatch {
                owner: 0,
                source: CardId::WoodCollector,
                source_activation_event_id: activation,
                cause_event_id: cause,
                created_round: 1,
                receipts: vec![cards::ScheduledReceipt {
                    round: 2,
                    goods: goods(&[(Good::Wood, 1)]),
                    resolution: cards::ReservationResolution::Receive
                }],
                repeat: cards::ScheduleRepeat::PerTrigger,
            })
            .is_err()
    );
    assert_eq!(game.state.card_table, before);
}

#[test]
fn cz_snitch_face_down_source_cannot_finish_an_already_prepared_ability_receipt() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![CardId::Woodcutter], vec![], vec![], vec![], vec![]]).unwrap();
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::Woodcutter,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    for _ in 0..100 {
        if game.state.lifecycle.front().is_some_and(|s| {
            matches!(s.effect, rounds::LifecycleEffect::ReceiveAbility { .. })
                && s.event.boundary.is_none()
        }) {
            break;
        }
        progress(&mut game);
    }
    assert!(game.state.lifecycle.front().is_some_and(|s| matches!(
        s.effect,
        rounds::LifecycleEffect::ReceiveAbility { .. }
    ) && s.event.boundary.is_none()));
    let collected_wood = game.state.players[0].inventory[&Good::Wood];
    let mut ordinary = game.clone();
    apply(&mut ordinary, Command::Advance);
    finish(&mut ordinary);
    assert_eq!(
        ordinary.state.players[0].inventory[&Good::Wood],
        collected_wood + 1,
        "the prepared Woodcutter receipt succeeds while its source is active"
    );
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, CardId::Woodcutter, activation, cause)
        .unwrap();
    let before = game.clone();
    assert!(
        game.apply("face-down-prepared-receipt", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], collected_wood);
}

#[test]
fn cz_snitch_face_down_academic_loses_its_extra_prerequisite_weight() {
    let mut game = fixture();
    let key = offer(&mut game).unwrap();
    assert!(
        game.state
            .card_table
            .plan_play_with_conditions(
                0,
                CardId::GoosePond,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                1
            )
            .is_ok()
    );
    choose(&mut game, key, CardId::Academic, goods(&[(Good::Food, 5)]));
    finish(&mut game);
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    assert!(
        game.state
            .card_table
            .plan_play_with_conditions(
                0,
                CardId::GoosePond,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                1
            )
            .is_err()
    );
}

#[test]
fn cz_snitch_face_down_teacher_disables_every_players_fee_choice_and_prepared_discount() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::TeacherOfNations, CardId::Snitch, CardId::Woodcutter],
        vec![CardId::Cook],
        vec![CardId::ClayMixer],
        vec![CardId::WellBuilder],
        vec![CardId::Fisherman],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::TeacherOfNations);
    let source = game
        .state
        .card_table
        .successful_plays()
        .find(|played| played.card == CardId::TeacherOfNations)
        .unwrap();
    let discount = CostChoice::OccupationFeeDiscount {
        source: game
            .state
            .card_table
            .rule_source(source.owner, source.card)
            .unwrap(),
    };
    assert_eq!(
        game.occupation_cost_choices(1),
        vec![CostChoice::Resources, discount.clone()]
    );
    let targets = [
        CardId::Woodcutter,
        CardId::Cook,
        CardId::ClayMixer,
        CardId::WellBuilder,
        CardId::Fisherman,
    ];
    let prepared = targets
        .iter()
        .enumerate()
        .map(|(player, &card)| {
            game.state
                .card_table
                .prepare_play(
                    player,
                    card,
                    &game.state.players[player].inventory,
                    discount.clone(),
                    Some(1),
                    1,
                )
                .unwrap()
        })
        .collect::<Vec<_>>();
    let key = offer(&mut game).unwrap();
    choose(
        &mut game,
        key,
        CardId::TeacherOfNations,
        goods(&[(Good::Food, 5)]),
    );
    finish(&mut game);
    assert_eq!(game.occupation_cost_choices(1), vec![CostChoice::Resources]);
    assert_eq!(
        game.state
            .card_table
            .activation(source.card)
            .unwrap()
            .event_id,
        source.event_id
    );
    assert!(
        game.state
            .card_table
            .successful_plays()
            .any(|played| played == source)
    );
    for (player, (&card, plan)) in targets.iter().zip(prepared).enumerate() {
        assert!(
            game.state
                .card_table
                .plan_play(player, card, discount.clone(), Some(1), 1)
                .is_err()
        );
        let mut table = game.state.card_table.clone();
        let before = table.clone();
        assert!(table.commit_play(plan, 100_000 + player as u64).is_err());
        assert_eq!(
            table, before,
            "a prepared discounted play cannot use face-down Teacher"
        );
    }
}

#[test]
fn cz_snitch_scoring_counts_physical_occupations_without_academic_or_returned_history_bonus() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Reeve, CardId::Academic, CardId::Snitch],
        vec![CardId::Woodcutter, CardId::WellBuilder, CardId::Fisherman],
        vec![CardId::DanceInstructor, CardId::ClayMixer, CardId::Patron],
        vec![],
        vec![],
    ])
    .unwrap();
    for (player, card) in [
        (0, CardId::Reeve),
        (0, CardId::Academic),
        (1, CardId::Woodcutter),
        (1, CardId::WellBuilder),
        (1, CardId::Fisherman),
        (2, CardId::DanceInstructor),
        (2, CardId::ClayMixer),
        (2, CardId::Patron),
    ] {
        activate(&mut game, player, card);
    }
    let activation = game
        .state
        .card_table
        .activation(CardId::DanceInstructor)
        .unwrap()
        .event_id;
    game.state
        .card_table
        .return_own_hand(2, CardId::DanceInstructor, activation)
        .unwrap();
    assert!(
        game.state
            .card_table
            .has_been_played(CardId::DanceInstructor)
    );
    let key = offer(&mut game).unwrap();
    assert_eq!(game.calculate_outcome().scores[1].cards, 0);
    choose(&mut game, key, CardId::Academic, goods(&[(Good::Food, 5)]));
    finish(&mut game);
    let scores = game.calculate_outcome().scores;
    assert_eq!(
        scores[0].cards, 3,
        "face-down Academic remains one physical occupation"
    );
    assert_eq!(
        scores[1].cards, 3,
        "Academic's inactive extra weight cannot break the three-card tie"
    );
    assert_eq!(
        scores[2].cards, 0,
        "returned DanceInstructor is history, not a third physical occupation"
    );
    let source = game
        .state
        .card_table
        .activation(CardId::Reeve)
        .unwrap()
        .event_id;
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, CardId::Reeve, source, cause)
        .unwrap();
    assert_eq!(
        game.calculate_outcome().scores[1].cards,
        0,
        "a face-down scoring provider gives no points"
    );
}

#[test]
fn cz_snitch_face_down_occupation_keeps_educators_three_occupation_fee_tier() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Educator,
            CardId::Academic,
            CardId::Snitch,
            CardId::Woodcutter,
        ],
        vec![CardId::Cook],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::Educator);
    activate(&mut game, 0, CardId::Academic);
    let key = offer(&mut game).unwrap();
    choose(&mut game, key, CardId::Academic, goods(&[(Good::Food, 5)]));
    finish(&mut game);
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 3);
    assert_eq!(game.state.card_table.active_owned(0).unwrap().len(), 2);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    for _ in 0..50 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        {
            break;
        }
        progress(&mut game);
    }
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Cook,
            cost: CostChoice::Resources,
        },
    );
    let choice = (0..100)
        .find_map(|_| {
            let choice = game.timing_observation().and_then(|timing| {
                timing
                    .choices
                    .into_iter()
                    .find(|choice| choice.source_card == CardId::Educator)
            });
            if choice.is_none() {
                progress(&mut game);
            }
            choice
        })
        .expect("foreign successful occupation offers the active Educator");
    assert_eq!(
        choice.effect,
        TimingEffect::GrantAction {
            action: cards::GrantedAction::PlayCard {
                occupation_food_cost: 2,
                allow_occupation: true,
                allow_minor: false,
            },
        }
    );
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    for _ in 0..50 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.player == 0 && pending.stage == Stage::ActionChoice)
        {
            break;
        }
        progress(&mut game);
    }
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Woodcutter,
            cost: CostChoice::Resources,
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 2);
    assert!(game.state.card_table.effect_is_active(CardId::Woodcutter));
}

#[test]
fn cz_snitch_face_down_craft_occupations_still_count_for_later_guildmaster_income() {
    for (target, good) in [
        (CardId::Cabinetmaker, Good::Wood),
        (CardId::Potter, Good::Clay),
        (CardId::Basketmaker, Good::Reed),
    ] {
        let mut game = Game::new(41, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![target, CardId::Snitch, CardId::Guildmaster],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate(&mut game, 0, target);
        let key = offer(&mut game).unwrap();
        choose(&mut game, key, target, goods(&[(Good::Food, 5)]));
        finish(&mut game);
        assert!(game.state.card_table.owned(0).unwrap().contains(&target));
        assert!(
            !game
                .state
                .card_table
                .active_owned(0)
                .unwrap()
                .contains(&target)
        );
        turn_zero(&mut game);
        let before = game.state.players[0]
            .inventory
            .get(&good)
            .copied()
            .unwrap_or(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "p5_occupation_or_family_growth".into(),
            },
        );
        for _ in 0..50 {
            if game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            {
                break;
            }
            progress(&mut game);
        }
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Guildmaster,
                cost: CostChoice::Resources,
            },
        );
        finish(&mut game);
        assert!(game.state.card_table.effect_is_active(CardId::Guildmaster));
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0),
            before + 2,
            "Guildmaster counts the physically owned face-down {target:?}"
        );
        assert!(game.state.lifecycle_trace.iter().any(|event| {
            matches!(
                &event.result,
                Some(rounds::LifecycleResult::ImmediateCardReceipt { card, from: GoodsSource::GeneralStock, goods: received, .. })
                    if *card == CardId::Guildmaster && received == &goods(&[(good, 2)])
            )
        }));
    }
}
