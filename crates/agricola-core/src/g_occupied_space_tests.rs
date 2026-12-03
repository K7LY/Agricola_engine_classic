use super::*;

fn id(raw: u32) -> CardId {
    CardId::try_from(raw).unwrap()
}

#[test]
fn g_occupied_spaces_register_source_defined_occupations() {
    for raw in [108031, 108056] {
        let card = cards::card(id(raw)).expect("G occupation executes");
        assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(card.prerequisite, cards::Prerequisite::None);
        assert_eq!(card.printed_points, 0);
    }
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-space-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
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
            game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { space, .. } if !["forest","build_rooms_or_stables","starting_player","day_laborer","occupation"].contains(&space.as_str())))
                .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
        };
        apply(game, command);
    }
    panic!("short G occupancy continuation");
}
fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}
fn fixture(card: CardId) -> Game {
    fixture_with_activation_round(card, 1)
}

fn fixture_with_activation_round(card: CardId, round: u8) -> Game {
    let mut game = Game::new(23, 0).unwrap();
    game.state.card_table = CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            card,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    game
}
#[test]
fn cowboy_takes_one_animal_from_supply_and_keeps_one_single_species_unused_cell() {
    use crate::farm::{Animal, AnimalPen, AnimalPlacement, CellId};
    let mut game = fixture(CardId::Cowboy);
    crate::set_current_round_space_for_test(&mut game, "sheep");
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "sheep")
        .unwrap()
        .accumulation = goods(&[(Good::Sheep, 3)]);
    game.state.players[1].workers[0] = Some("sheep".into());
    let place = Command::Place {
        player: 0,
        worker: 0,
        space: "sheep".into(),
    };
    assert!(game.legal_actions().contains(&place));
    apply(&mut game, place);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|space| space.id == "sheep")
            .unwrap()
            .accumulation,
        goods(&[(Good::Sheep, 3)])
    );
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::GoodsReceiveAfter
            && event.goods.iter().any(|receipt| {
                receipt.from == GoodsSource::GeneralStock
                    && receipt.goods == goods(&[(Good::Sheep, 1)])
            })
    }));

    let farm = &game.state.players[0].farm;
    let stock = goods(&[(Good::Sheep, 2), (Good::Cattle, 3)]);
    let capacities = cards::animal_capacities(farm, &[CardId::Cowboy, CardId::CowBell]).unwrap();
    let layout = crate::livestock::recommend_housing(&capacities, &stock).unwrap();
    assert!(layout.released.is_empty());
    let pens: Vec<_> = layout
        .placements
        .iter()
        .filter(|placement| matches!(placement.pen, AnimalPen::CowboyCell { .. }))
        .collect();
    assert_eq!(pens.len(), 1);
    let AnimalPen::CowboyCell { cell } = pens[0].pen else {
        unreachable!()
    };
    assert!(farm.unused_cells().contains(&cell));
    let other = farm
        .unused_cells()
        .into_iter()
        .find(|&other| other != cell)
        .unwrap();
    let sheep = |pen| AnimalPlacement {
        pen,
        animal: Animal::Sheep,
        count: 1,
    };
    let cattle = |pen| AnimalPlacement {
        pen,
        animal: Animal::Cattle,
        count: 1,
    };
    for conflicting in [
        vec![
            sheep(AnimalPen::CowboyCell { cell }),
            sheep(AnimalPen::CowboyCell { cell: other }),
        ],
        vec![
            sheep(AnimalPen::CowboyCell { cell }),
            cattle(AnimalPen::CowboyCell { cell }),
        ],
        vec![
            sheep(AnimalPen::CowboyCell { cell }),
            cattle(AnimalPen::FarmCell { cell }),
        ],
    ] {
        assert!(crate::livestock::validate_animal_layout(&capacities, &conflicting).is_err());
    }
    let stale_site = CellId::new(4, 2).unwrap();
    let farm = farm
        .plan(farm::FarmPlan::Plow {
            cells: vec![stale_site],
            source: PlowSource::Ordinary,
        })
        .unwrap()
        .0;
    let capacities = cards::animal_capacities(&farm, &[CardId::Cowboy]).unwrap();
    assert!(
        capacities
            .iter()
            .all(|capacity| capacity.pen != AnimalPen::CowboyCell { cell: stale_site })
    );
}

#[test]
fn diplomat_counts_only_real_final_round_placements_using_its_permission() {
    let card = CardId::Diplomat;
    let spaces = ["day_laborer", "grain_seeds", "starting_player"];
    for (played_round, maximum_uses) in [(7, 2), (8, 1)] {
        let mut game = fixture_with_activation_round(card, played_round);
        game.state.players[0].workers.resize(3, None);
        game.state.players[1].workers = vec![Some(spaces[0].into()), Some(spaces[1].into())];
        game.state.players[2].workers[0] = Some(spaces[2].into());
        let source = game.state.card_table.rule_source(0, card).unwrap();
        let permission =
            |g: &Game, space| g.placement_permission(0, WorkerRef::Family { index: 2 }, space);
        game.state.round = 13;
        assert!(permission(&game, spaces[0]).is_err());

        game.state.round = 14;
        let mut only_guest = guest(Some("fishing"));
        only_guest.round = 14;
        game.state.players[1].guest_workers.push(only_guest);
        assert!(permission(&game, "fishing").is_err());
        assert!(permission(&game, "reed_bank").unwrap().is_none());
        for (worker, space) in spaces.into_iter().take(maximum_uses).enumerate() {
            game.state.current_player = Some(0);
            let command = Command::Place {
                player: 0,
                worker,
                space: space.into(),
            };
            assert!(game.legal_actions().contains(&command));
            apply(&mut game, command);
            until(&mut game, settled);
            assert_eq!(game.source_uses(source.use_key()), worker as u32 + 1);
        }
        assert!(permission(&game, spaces[maximum_uses]).is_err());
    }
}

#[test]
fn love_messenger_reserves_only_the_first_person_and_keeps_the_shared_occupation_open() {
    use crate::farm::{CellId, FarmPlan};
    let card = CardId::LoveMessenger;
    let tutor = CardId::FieldWorker;
    let mut game = Game::new(23, 1).unwrap();
    game.state.card_table =
        CardTable::new([vec![card], vec![tutor], vec![], vec![], vec![]]).unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            card,
            &Inventory::new(),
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
    for actor in &mut game.state.players[..2] {
        actor.farm = actor
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0;
    }
    game.state.players[1].inventory = goods(&[(Good::Food, 4)]);
    let space = "family_growth_then_minor";
    let player = 1;
    let worker = WorkerRef::Family { index: 0 };
    game.state.round = 3;
    assert!(game.can_grow_family_with_person(player, space, worker));

    game.state.round = 2;
    crate::set_current_round_space_for_test(&mut game, space);
    assert!(game.can_grow_family_with_person(0, space, worker));
    let first = Command::Place {
        player,
        worker: 0,
        space: space.into(),
    };
    assert!(!game.legal_actions().contains(&first));
    assert!(game.apply("reserved-growth", first).is_err());
    let mut late = game.clone();
    late.state.round = 13;
    let shared = "p5_occupation_or_family_growth";
    let place = Command::Place {
        player,
        worker: 0,
        space: shared.into(),
    };
    assert!(late.legal_actions().contains(&place));
    apply(&mut late, place);
    until(&mut late, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    assert!(late.legal_actions().iter().any(|command| matches!(command,
        Command::ChooseCard { card, .. } if *card == tutor
    )));
    assert!(
        !late
            .legal_actions()
            .contains(&Command::ChooseFamilyGrowth { player })
    );
    assert!(
        late.apply(
            "reserved-shared-growth",
            Command::ChooseFamilyGrowth { player }
        )
        .is_err()
    );

    apply(
        &mut game,
        Command::Place {
            player,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    until(&mut game, settled);
    game.state.current_player = Some(player);
    let second = Command::Place {
        player,
        worker: 1,
        space: space.into(),
    };
    assert!(game.legal_actions().contains(&second));
    apply(&mut game, second);
    until(&mut game, |game| {
        game.state.players[player].workers.len() == 3
    });
}

#[test]
fn lawyer_receives_distinct_materials_and_uses_the_actual_round_thirteen_space() {
    let card = CardId::Lawyer;
    let mut game = Game::new(23, 0).unwrap();
    game.state.card_table = CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
        matches!(command, Command::ChooseCard { card: candidate, .. } if *candidate == card)
    })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| {
        game.immediate_card_choice_observation().is_some()
    });
    let options = game.immediate_card_choice_observation().unwrap().options;
    assert_eq!(options.len(), 6);
    assert!(options.iter().all(|option| matches!(option,
        ImmediateCardOption::Receive { goods } if goods.len() == 2 && goods.values().all(|&quantity| quantity == 1)
    )));
    let choice = goods(&[(Good::Clay, 1), (Good::Reed, 1)]);
    apply(
        &mut game,
        Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: card,
            option: ImmediateCardOption::Receive { goods: choice },
        },
    );
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), Some(&1));

    game.state.round = 13;
    game.state.current_player = Some(0);
    let scheduled = game.round_order[12].clone();
    let space = scheduled.as_str();
    crate::set_current_round_space_for_test(&mut game, space);
    game.state.players[1].workers[0] = Some(space.into());
    game.state.players[2].workers[0] = Some("forest".into());
    let worker = WorkerRef::Family { index: 1 };
    assert!(game.placement_permission(0, worker, "forest").is_err());
    game.state.round = 12;
    assert!(game.placement_permission(0, worker, space).is_err());
    game.state.round = 14;
    assert!(matches!(
        game.placement_permission(0, worker, space),
        Ok(Some(stored_goods::PlacementPermission::SourceAccess(source))) if source.card() == card
    ));
    game.state.round = 13;
    let place = Command::Place {
        player: 0,
        worker: 1,
        space: space.into(),
    };
    assert!(game.legal_actions().contains(&place));
    apply(&mut game, place);
    until(&mut game, |game| {
        game.state.players[0].workers[1].as_deref() == Some(space)
    });
}

#[test]
fn g_helper_uses_printed_compound_spaces_only_and_never_own_occupants() {
    let mut game = fixture(id(108031));
    game.state.round = 14;
    for space in [
        "build_rooms_or_stables",
        "p5_build_room_or_traveling_players",
        "major_or_minor",
        "renovate_then_improvement",
        "renovate_then_fences",
    ] {
        game.state.players[1].workers[0] = Some(space.into());
        let permission = game
            .placement_permission(0, WorkerRef::Family { index: 0 }, space)
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(permission).unwrap()["source"]["card"],
            "108031"
        );
        game.state.players[0].workers[1] = Some(space.into());
        assert!(
            game.placement_permission(0, WorkerRef::Family { index: 0 }, space)
                .is_err()
        );
        game.state.players[0].workers[1] = None;
    }
    for space in [
        "starting_player",
        "day_laborer",
        "occupation",
        "forest",
        "fences",
    ] {
        game.state.players[1].workers[0] = Some(space.into());
        assert!(
            game.placement_permission(0, WorkerRef::Family { index: 0 }, space)
                .is_err()
        );
    }
}
#[test]
fn g_understudy_counts_exactly_one_own_family_or_guest_and_excludes_reed_hut() {
    let mut game = fixture(id(108056));
    let family = WorkerRef::Family { index: 1 };
    game.state.players[0].workers[0] = Some("day_laborer".into());
    assert!(game.placement_permission(0, family, "day_laborer").is_ok());
    game.state.players[0].guest_workers.push(guest(None));
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert!(
        game.placement_permission(0, WorkerRef::Guest { index: 0 }, "day_laborer")
            .is_ok()
    );
    assert!(
        game.placement_permission(0, WorkerRef::ReedHut, "day_laborer")
            .is_err()
    );
    game.state.players[0].newborns.insert(0);
    assert!(game.placement_permission(0, family, "day_laborer").is_ok());
    game.state.players[0]
        .workers
        .push(Some("day_laborer".into()));
    game.state.players[0].newborns.insert(2);
    assert!(game.placement_permission(0, family, "day_laborer").is_err());
    game.state.players[0].workers.pop();
    game.state.players[1].workers[0] = Some("day_laborer".into());
    assert!(game.placement_permission(0, family, "day_laborer").is_err());
    game.state.players[1].workers[0] = None;
    game.state.players[0].workers[0] = None;
    game.state.players[0].guest_workers.clear();
    game.state.players[0]
        .guest_workers
        .push(worker_availability::GuestWorker {
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            use_decision: worker_availability::GuestUseDecision::Accepted,
            round: 1,
            space: Some("day_laborer".into()),
        });
    assert!(game.placement_permission(0, family, "day_laborer").is_ok());
    game.state.players[0].guest_workers.clear();
    game.state.players[0].reed_hut_resident = Some(worker_availability::ReedHutResident {
        activation_event_id: 1,
        space: Some("day_laborer".into()),
    });
    assert!(game.placement_permission(0, family, "day_laborer").is_err());
}
#[test]
fn g_understudy_rejects_empty_pure_accumulation_but_preserves_direct_combined_goods() {
    let mut game = fixture(id(108056));
    for space in ["forest", "p5_reed_stone_wood"] {
        game.state.players[0].workers[0] = Some(space.into());
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == space)
            .unwrap()
            .accumulation
            .clear();
        assert_eq!(
            game.placement_permission(0, WorkerRef::Family { index: 1 }, space)
                .is_ok(),
            space == "p5_reed_stone_wood"
        );
    }
}
#[test]
fn g_understudy_delayed_body_rejects_new_occupant_and_deactivated_source() {
    for source_loss in [false, true] {
        let card = id(108056);
        let mut game = fixture(card);
        game.state.players[0].workers[0] = Some("day_laborer".into());
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "day_laborer".into(),
            },
        );
        until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::WorkerPlaceBody)
                && g.state.lifecycle.is_empty()
        });
        if source_loss {
            let event = game.state.card_table.activation(card).unwrap().event_id;
            game.state
                .card_table
                .deactivate_occupation(0, card, event, 999)
                .unwrap();
        } else {
            game.state.players[1].workers[0] = Some("day_laborer".into());
        }
        let before = game.clone();
        assert!(
            game.apply("stale-understudy-body", Command::Advance)
                .is_err()
        );
        assert!(game == before, "rejected stale placement changed the game");
    }
}
#[test]
fn g_understudy_borrowed_permission_uses_borrower_family_and_live_lease() {
    use occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease};
    let card = id(108056);
    let mut game = Game::new(23, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![card],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [(0, CardId::JackOfAllTrades), (2, card)] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    let event_id = game.allocate_id().unwrap();
    let source = BorrowedRuleSource {
        jack: game
            .state
            .card_table
            .physical_rule_source(0, CardId::JackOfAllTrades)
            .unwrap(),
        copied: game.state.card_table.physical_rule_source(2, card).unwrap(),
        event_id,
    };
    game.state
        .card_table
        .install_occupation_lease(OccupationLease {
            source,
            expiry: LeaseExpiry::NextWorkTurn {
                work_phase_event_id: game.state.round_context.work_id,
                actor: 0,
            },
        })
        .unwrap();
    game.state.players[2].workers[0] = Some("day_laborer".into());
    assert!(
        game.placement_permission(0, WorkerRef::Family { index: 1 }, "day_laborer")
            .is_err()
    );
    game.state.players[2].workers[0] = None;
    game.state.players[0].workers[0] = Some("day_laborer".into());
    let permission = game
        .placement_permission(0, WorkerRef::Family { index: 1 }, "day_laborer")
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(permission).unwrap()["kind"],
        "borrowed"
    );
    let activation = game.state.card_table.activation(card).unwrap().event_id;
    game.state
        .card_table
        .deactivate_occupation(2, card, activation, 999)
        .unwrap();
    assert!(
        game.placement_permission(0, WorkerRef::Family { index: 1 }, "day_laborer")
            .is_err()
    );
}
fn normal_play(game: &mut Game, card: CardId) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ChooseCard{card:candidate,..} if *candidate==card))
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
    until(game, |g| {
        settled(g) && g.state.round == 2 && g.state.current_player == Some(0)
    });
}
fn normal_reused_receipt(game: &mut Game, space: &str, first_player: usize) {
    let before = game.state.clone();
    let command = Command::Place {
        player: 0,
        worker: 1,
        space: space.into(),
    };
    assert!(game.legal_actions().contains(&command));
    let value = serde_json::to_value(&game).unwrap();
    let mut restored: Game = serde_json::from_value(value).unwrap();
    let reply = game
        .apply("g-normal-reused-space", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("g-normal-reused-space", command.clone())
            .unwrap(),
        reply
    );
    assert!(*game == once, "accepted retry changed the complete game");
    assert_eq!(
        restored.apply("g-normal-reused-space", command).unwrap(),
        reply
    );
    until(game, settled);
    until(&mut restored, settled);
    assert!(
        *game == restored,
        "save continuation changed the complete game"
    );
    let occupants = game.space_occupants(space);
    assert_eq!(occupants.len(), 2);
    assert!(occupants.contains(&WorkerPlacement {
        player: 0,
        worker: WorkerRef::Family { index: 1 }
    }));
    assert!(occupants.contains(&WorkerPlacement {
        player: first_player,
        worker: WorkerRef::Family { index: 0 }
    }));
    if space == "day_laborer" {
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            before.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                + 2
        );
    }
    if space == "build_rooms_or_stables" {
        assert_eq!(game.state.players[0].farm.stables().len(), 1);
    }
    game.validate().unwrap();
    assert_replay(game);
    apply(game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
#[test]
fn g_understudy_normal_deal_double_family_receipt_save_retry_undo_public_record() {
    let card = id(108056);
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&card)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
    normal_play(&mut game, card);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    until(&mut game, |g| {
        settled(g) && g.state.round == 2 && g.state.current_player == Some(0)
    });
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    normal_reused_receipt(&mut game, "day_laborer", 0);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&food)
    );
}
#[test]
fn g_helper_normal_deal_occupied_combined_space_receipt_save_retry_undo_public_record() {
    let card = id(108031);
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&card)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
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
            .any(|c| matches!(c,Command::ChooseCard{card:candidate,..} if *candidate==card))
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        settled(g) && g.state.current_player == Some(1)
    });
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_wood_4".into(),
        },
    );
    until(&mut game, |g| {
        settled(g) && g.state.current_player == Some(0)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "forest".into(),
        },
    );
    until(&mut game, |g| {
        settled(g) && g.state.round == 2 && g.state.current_player == Some(0)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    until(&mut game, |g| {
        settled(g) && g.state.current_player == Some(1)
    });
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |g| {
        settled(g) && g.state.current_player == Some(0)
    });
    normal_reused_receipt(&mut game, "build_rooms_or_stables", 1);
}

fn guest(space: Option<&str>) -> worker_availability::GuestWorker {
    worker_availability::GuestWorker {
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        use_decision: worker_availability::GuestUseDecision::Accepted,
        round: 1,
        space: space.map(str::to_owned),
    }
}

fn assert_replay(game: &Game) {
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "replay changed raw State"
    );
    assert!(
        replay.record() == record,
        "replay changed the complete public record"
    );
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        let mut rebuilt = replay.game().observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        rebuilt.undo_available_for = None;
        rebuilt.undo_barrier_warning = None;
        assert!(
            serde_json::to_value(live).unwrap() == serde_json::to_value(rebuilt).unwrap(),
            "viewer {viewer}: replay changed the complete observation"
        );
    }
}

#[test]
fn g_understudy_guest_timing_categories_qualify_on_both_sides_but_reed_hut_does_not() {
    use worker_availability::GuestPlacementTiming;
    for timing in [
        GuestPlacementTiming::Ordinary,
        GuestPlacementTiming::AfterOrdinaryPeople,
        GuestPlacementTiming::RoomResident {
            activation_event_id: 1,
        },
    ] {
        let mut game = fixture(id(108056));
        let mut person = guest(None);
        person.timing = timing;
        game.state.players[0].guest_workers.push(person);
        game.state.players[0].workers[0] = Some("day_laborer".into());
        let expected = game
            .placement_permission(0, WorkerRef::Family { index: 1 }, "day_laborer")
            .unwrap();
        assert!(expected.is_some());
        assert_eq!(
            game.placement_permission(0, WorkerRef::Guest { index: 0 }, "day_laborer")
                .unwrap(),
            expected
        );
        assert!(
            game.placement_permission(0, WorkerRef::ReedHut, "day_laborer")
                .is_err()
        );
        game.state.players[0].workers[0] = None;
        game.state.players[0].guest_workers[0].space = Some("day_laborer".into());
        assert_eq!(
            game.placement_permission(0, WorkerRef::Family { index: 0 }, "day_laborer")
                .unwrap(),
            expected
        );
        assert!(
            game.placement_permission(0, WorkerRef::ReedHut, "day_laborer")
                .is_err()
        );
        game.state.players[1].workers[0] = Some("day_laborer".into());
        assert!(
            game.placement_permission(0, WorkerRef::Family { index: 0 }, "day_laborer")
                .is_err()
        );
        game.state.players[1].workers[0] = None;
        game.state.players[0].guest_workers.clear();
        game.state.players[0].reed_hut_resident = Some(worker_availability::ReedHutResident {
            activation_event_id: 1,
            space: Some("day_laborer".into()),
        });
        assert!(
            game.placement_permission(0, WorkerRef::Family { index: 0 }, "day_laborer")
                .is_err()
        );
    }
}

fn activate(game: &mut Game, owner: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            owner,
            card,
            &game.state.players[owner].inventory,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}

#[test]
fn g_understudy_actual_paid_guest_creation_and_available_guest_placement_work_in_both_roles() {
    let mut generated = Game::new(23, 0).unwrap();
    generated.state.card_table = CardTable::new([
        vec![id(108056), CardId::Guest],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    generated.state.players[0].inventory.insert(Good::Food, 10);
    activate(&mut generated, 0, id(108056));
    apply(
        &mut generated,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut generated, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::Guest,
                    ..
                }
            )
        })
    });
    apply(
        &mut generated,
        Command::ChooseCard {
            player: 0,
            card: CardId::Guest,
            cost: CostChoice::Resources,
        },
    );
    until(&mut generated, settled);
    assert_eq!(generated.state.players[0].inventory[&Good::Food], 8);
    assert_eq!(generated.state.players[0].guest_workers.len(), 1);
    assert!(matches!(
        generated.guest_availability(0, 0).unwrap(),
        worker_availability::WorkerAvailability::OutsideRound { round: 2 }
    ));
    until(&mut generated, |g| {
        settled(g) && g.state.round == 2 && g.state.current_player == Some(0)
    });
    assert!(generated.guest_availability(0, 0).unwrap().is_available());
    for guest_first in [false, true] {
        let mut game = generated.clone();
        let first = if guest_first {
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: "day_laborer".into(),
            }
        } else {
            Command::Place {
                player: 0,
                worker: 0,
                space: "day_laborer".into(),
            }
        };
        apply(&mut game, first);
        until(&mut game, |g| {
            settled(g) && g.state.current_player == Some(0)
        });
        let second = if guest_first {
            Command::Place {
                player: 0,
                worker: 0,
                space: "day_laborer".into(),
            }
        } else {
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: "day_laborer".into(),
            }
        };
        assert!(game.legal_actions().contains(&second));
        let food = game.state.players[0].inventory[&Good::Food];
        let expected = game.state.card_table.rule_source(0, id(108056)).unwrap();
        let reply = game
            .apply("actual-guest-second-person", second.clone())
            .unwrap();
        assert_eq!(
            game.state.pending.as_ref().unwrap().placement_permission,
            Some(stored_goods::PlacementPermission::SourceAccess(expected))
        );
        let once = game.clone();
        assert_eq!(
            game.apply("actual-guest-second-person", second).unwrap(),
            reply
        );
        assert!(game == once, "Guest retry changed the complete game");
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        until(&mut game, settled);
        until(&mut saved, settled);
        assert!(
            game == saved,
            "Guest save continuation changed the complete game"
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], food + 2);
        assert_eq!(game.space_occupants("day_laborer").len(), 2);
        assert_eq!(
            game.state.players[0].workers[0].as_deref(),
            Some("day_laborer")
        );
        assert_eq!(
            game.state.players[0].guest_workers[0].space.as_deref(),
            Some("day_laborer")
        );
    }
}

#[test]
fn g_occupied_spaces_real_paid_jack_lease_captures_source_build_cost_and_expires_after_turn() {
    use occupation_sources::LeaseExpiry;
    for (card, space) in [
        (id(108056), "day_laborer"),
        (id(108031), "build_rooms_or_stables"),
    ] {
        let mut game = Game::new(23, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![CardId::JackOfAllTrades],
            vec![],
            vec![card],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Food, 10), (Good::Wood, 4)]);
        activate(&mut game, 0, CardId::JackOfAllTrades);
        activate(&mut game, 2, card);
        let physical_owner_inventory = game.state.players[2].inventory.clone();
        let occupant = if card == id(108056) { 0 } else { 1 };
        game.state.players[occupant].workers[0] = Some(space.into());
        let visitor = if occupant == 0 { 1 } else { 0 };
        let later = if occupant == 0 {
            "p5_reed_stone_wood"
        } else {
            "p5_build_room_or_traveling_players"
        };
        // Controlled positions isolate placement rights; the lease and fee below
        // are created by the real Game ability, not installed in the CardTable.
        if occupant == 0 {
            game.state.players[0].guest_workers.push(guest(Some(later)));
        } else {
            game.state.players[1].workers[1] = Some(later.into());
        }
        let available_guest = game.state.players[0].guest_workers.len();
        game.state.players[0].guest_workers.push(guest(None));
        let key = game
            .state
            .card_table
            .rule_source(0, CardId::JackOfAllTrades)
            .unwrap()
            .boundary_key(0);
        let command = Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation { owner: 2, card },
        };
        assert!(game.during_ability_choices().contains(&command));
        apply(&mut game, command);
        until(&mut game, |g| {
            g.state.card_table.occupation_lease().is_some()
                && g.state.lifecycle.is_empty()
                && g.timing_observation().is_none()
        });
        let lease = game.state.card_table.occupation_lease().unwrap();
        assert_eq!(
            lease.expiry,
            LeaseExpiry::NextWorkTurn {
                work_phase_event_id: game.state.round_context.work_id,
                actor: 0
            }
        );
        assert_eq!(
            lease.source.copied,
            game.state.card_table.physical_rule_source(2, card).unwrap()
        );
        assert_eq!(
            lease.source.jack,
            game.state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap()
        );
        assert_eq!(lease.rule_source().user(), 0);
        assert_eq!(lease.rule_source().stock(), lease.source.jack);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 9);
        let permission = game
            .placement_permission(0, WorkerRef::Family { index: visitor }, space)
            .unwrap();
        assert_eq!(
            permission,
            Some(stored_goods::PlacementPermission::SourceAccess(
                lease.rule_source()
            ))
        );
        assert!(
            game.placement_permission(
                0,
                WorkerRef::Guest {
                    index: available_guest
                },
                later
            )
            .unwrap()
            .is_some()
        );
        let command = Command::Place {
            player: 0,
            worker: visitor,
            space: space.into(),
        };
        apply(&mut game, command);
        assert_eq!(
            game.state.pending.as_ref().unwrap().placement_permission,
            permission
        );
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        until(&mut game, settled);
        until(&mut saved, settled);
        assert!(
            game == saved,
            "borrowed placement save continuation changed the game"
        );
        assert!(game.state.card_table.occupation_lease().is_none());
        assert!(!game.state.card_table.rule_source_live(lease.rule_source()));
        assert_eq!(game.state.players[2].inventory, physical_owner_inventory);
        assert_eq!(game.space_occupants(space).len(), 2);
        if card == id(108056) {
            assert_eq!(game.state.players[0].inventory[&Good::Food], 11);
        } else {
            assert_eq!(game.state.players[0].farm.stables().len(), 1);
            assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
            assert_eq!(game.state.players[0].inventory[&Good::Food], 9);
        }
        for _ in 0..300 {
            if settled(&game) && game.state.current_player == Some(0) {
                break;
            }
            let command = if let Some(timing) = game.timing_observation() {
                Command::FinishTiming {
                    player: timing.player,
                }
            } else {
                game.legal_actions().into_iter().find(|command| matches!(command,
                    Command::Place { space: candidate, .. } if candidate != later
                        && !["occupation", "starting_player", "build_rooms_or_stables"].contains(&candidate.as_str())))
                    .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
            };
            apply(&mut game, command);
        }
        assert!(settled(&game) && game.state.current_player == Some(0));
        assert_eq!(game.space_occupants(later).len(), 1);
        assert!(
            game.guest_availability(0, available_guest)
                .unwrap()
                .is_available()
        );
        assert!(
            game.placement_permission(
                0,
                WorkerRef::Guest {
                    index: available_guest
                },
                later
            )
            .is_err()
        );
        let before = game.clone();
        assert!(
            game.apply(
                "expired-real-jack-placement",
                Command::PlaceGuest {
                    player: 0,
                    guest: available_guest,
                    space: later.into(),
                }
            )
            .is_err()
        );
        assert!(
            game == before,
            "expired-source rejection changed the complete game"
        );
    }
}

#[test]
fn g_understudy_claim_bypass_requires_current_occupant_after_real_bagpiper_return() {
    for returns in [false, true] {
        let mut game = Game::new(23, 0).unwrap();
        game.state.players[0].inventory.insert(Good::Food, 10);
        game.state.card_table = CardTable::new([
            vec![id(108056), CardId::OpinionLeader, CardId::Bagpiper],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate(&mut game, 0, id(108056));
        activate(&mut game, 0, CardId::OpinionLeader);
        let space = if returns { "occupation" } else { "day_laborer" };
        let source = game
            .state
            .card_table
            .rule_source(0, CardId::OpinionLeader)
            .unwrap();
        game.claim_action_space(
            0,
            AbilityReceiptSource {
                key: source.boundary_key(0),
                source,
                trigger_event_id: source.activation_event_id(),
            },
            space.into(),
        )
        .unwrap();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
        if returns {
            until(&mut game, |g| {
                g.legal_actions().iter().any(|c| {
                    matches!(
                        c,
                        Command::ChooseCard {
                            card: CardId::Bagpiper,
                            ..
                        }
                    )
                })
            });
            apply(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card: CardId::Bagpiper,
                    cost: CostChoice::Resources,
                },
            );
        }
        until(&mut game, settled);
        assert!(game.claimed_space_used(0, space));
        assert_eq!(game.space_occupants(space).len(), usize::from(!returns));
        let quote = game.placement_permission(0, WorkerRef::Family { index: 1 }, space);
        if returns {
            assert!(
                quote.is_err(),
                "historical use with no current occupant cannot acquire Understudy access"
            );
            assert!(game.state.lifecycle_trace.iter().any(|entry| entry.boundary.is_none()
                && matches!(&entry.result, Some(LifecycleResult::PlayingWorkerReturn { returned })
                    if returned.source.card == CardId::Bagpiper && returned.worker == (WorkerRef::Family { index: 0 }))));
        } else {
            assert_eq!(
                quote.unwrap(),
                Some(stored_goods::PlacementPermission::SourceAccess(
                    game.state.card_table.rule_source(0, id(108056)).unwrap()
                ))
            );
        }
    }
}

#[test]
fn g_understudy_empty_room_or_traveling_players_keeps_only_an_affordable_room_branch() {
    for affordable in [false, true] {
        let mut game = fixture(id(108056));
        let space = "p5_build_room_or_traveling_players";
        game.state.players[0].workers[0] = Some(space.into());
        game.state
            .spaces
            .iter_mut()
            .find(|candidate| candidate.id == space)
            .unwrap()
            .accumulation
            .clear();
        if affordable {
            game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2)]);
        } else {
            game.state.players[0].inventory.clear();
        }
        let command = Command::Place {
            player: 0,
            worker: 1,
            space: space.into(),
        };
        let before = game.clone();
        assert_eq!(game.legal_actions().contains(&command), affordable);
        if affordable {
            apply(&mut game, command);
            until(&mut game, |g| {
                g.legal_actions().iter().any(|command| matches!(command,
                Command::ChooseFarm { plan: farm::FarmPlan::Build { rooms, .. }, .. } if !rooms.is_empty()))
            });
            let build = game
                .legal_actions()
                .into_iter()
                .find(|command| {
                    matches!(command,
                Command::ChooseFarm { plan: farm::FarmPlan::Build { rooms, stables }, .. }
                    if rooms.len() == 1 && stables.is_empty())
                })
                .unwrap();
            apply(&mut game, build);
            until(&mut game, settled);
            assert_eq!(game.state.players[0].farm.room_count(), 3);
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0),
                0
            );
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Reed)
                    .copied()
                    .unwrap_or(0),
                0
            );
        } else {
            assert!(game.apply("unaffordable-empty-compound", command).is_err());
            assert!(
                game == before,
                "empty compound rejection changed the complete game"
            );
        }
    }
}
