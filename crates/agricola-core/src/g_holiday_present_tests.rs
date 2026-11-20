use super::*;

fn present() -> CardId {
    CardId::try_from(108083).unwrap()
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-present-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..160 {
        if stop(game) {
            return;
        }
        let command = if let Some(t) = game.timing_observation() {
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
            game.recommend().unwrap()
        };
        apply(game, command);
    }
    panic!("short Holiday Present continuation");
}

fn fixture(begging: u32) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Clay, 2), (Good::Food, 2)]);
    game.state.players[0].begging = begging;
    game.state.card_table =
        CardTable::new([vec![present()], vec![], vec![], vec![], vec![]]).unwrap();
    game
}

fn play(game: &mut Game, cost: Good) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card: present(),
            cost: CostChoice::ResourceAlternative {
                goods: goods(&[(cost, 1)]),
            },
        },
    );
    until(game, |g| g.immediate_card_choice_observation().is_some());
}

#[test]
fn g_holiday_present_begging_choice_is_exclusive_and_save_retry_undo_safe() {
    let mut game = fixture(2);
    let before = game.state.clone();
    play(&mut game, Good::Clay);
    assert_eq!(
        game.immediate_card_choice_observation()
            .unwrap()
            .options
            .len(),
        4
    );
    let invalid = Command::ChooseImmediateCardEffect {
        player: 0,
        source_card: present(),
        option: ImmediateCardOption::DiscardBegging { amount: 2 },
    };
    let unchanged = game.clone();
    assert!(game.apply("present-invalid", invalid).is_err());
    assert_eq!(game, unchanged);
    let command = Command::ChooseImmediateCardEffect {
        player: 0,
        source_card: present(),
        option: ImmediateCardOption::DiscardBegging { amount: 1 },
    };
    let receipt = game.apply("present-begging", command.clone()).unwrap();
    assert_eq!(game.apply("present-begging", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].begging, 1);
    assert_eq!(game.state.players[0].inventory[&Good::Clay], 1);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
    assert!(
        [Good::Sheep, Good::Boar, Good::Cattle]
            .iter()
            .all(|g| !game.state.players[0].inventory.contains_key(g))
    );
    assert!(game.state.card_table.hand(1).unwrap().contains(&present()));
    assert!(game.ledger.iter().any(|e| matches!(
        e.decision,
        Some(RecordDecision::ChooseImmediateCardEffect {
            option: ImmediateCardOption::DiscardBegging { amount: 1 },
            ..
        })
    )));
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_holiday_present_without_begging_offers_each_species_and_passes_after_housing() {
    for animal in [Good::Sheep, Good::Boar, Good::Cattle] {
        let mut game = fixture(0);
        play(&mut game, Good::Wood);
        assert_eq!(
            game.immediate_card_choice_observation()
                .unwrap()
                .options
                .len(),
            3
        );
        assert!(!game.legal_actions().iter().any(|c| matches!(
            c,
            Command::ChooseImmediateCardEffect {
                option: ImmediateCardOption::DiscardBegging { .. },
                ..
            }
        )));
        apply(
            &mut game,
            Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: present(),
                option: ImmediateCardOption::Receive {
                    goods: goods(&[(animal, 1)]),
                },
            },
        );
        until(&mut game, |g| g.housing_observation().is_some());
        assert!(
            game.state
                .card_table
                .active_owned(0)
                .unwrap()
                .contains(&present())
        );
        assert!(!game.state.card_table.hand(1).unwrap().contains(&present()));
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory.get(&animal), Some(&1));
        assert!(game.state.card_table.hand(1).unwrap().contains(&present()));
    }
}

#[test]
fn g_holiday_present_received_animal_can_cook_before_housing() {
    let mut game = fixture(0);
    let ready = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Fireplace2,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(ready, event).unwrap();
    play(&mut game, Good::Wood);
    apply(
        &mut game,
        Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: present(),
            option: ImmediateCardOption::Receive {
                goods: goods(&[(Good::Boar, 1)]),
            },
        },
    );
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ConvertCard {
                    card: CardId::Fireplace2,
                    recipe_index: 2,
                    ..
                }
            )
        })
    });
    let cooking = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::ConvertCard {
                    card: CardId::Fireplace2,
                    recipe_index: 2,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, cooking);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), None);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 4);
    assert!(game.state.card_table.hand(1).unwrap().contains(&present()));
}

#[test]
fn g_holiday_present_normal_eg_deal_replays_the_typed_choice() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[cards::Deck::E, cards::Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&present())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::G]).unwrap();
    for (player, space) in [
        (0, "forest"),
        (1, "fishing"),
        (2, "grain_seeds"),
        (3, "clay_pit"),
        (4, "reed_bank"),
    ] {
        apply(
            &mut game,
            Command::Place {
                player,
                worker: 0,
                space: space.into(),
            },
        );
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
    }
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: present(),
            cost: CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Wood, 1)]),
            },
        },
    );
    until(&mut game, |g| {
        g.immediate_card_choice_observation().is_some()
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let command = Command::ChooseImmediateCardEffect {
        player: 0,
        source_card: present(),
        option: ImmediateCardOption::Receive {
            goods: goods(&[(Good::Cattle, 1)]),
        },
    };
    let receipt = game.apply("normal-present", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-present", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(restored.apply("normal-present", command).unwrap(), receipt);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_holiday_present_printed_alternative_cost_and_passing_disposition() {
    let d = cards::card(present()).unwrap();
    assert_eq!(
        d.cost,
        cards::CardCost::ResourceAlternatives {
            options: vec![goods(&[(Good::Wood, 1)]), goods(&[(Good::Clay, 1)])],
        }
    );
    assert_eq!(d.prerequisite, cards::Prerequisite::None);
    assert_eq!(d.printed_points, 0);
    assert_eq!(d.play_disposition, cards::PlayDisposition::PassLeft);
}
