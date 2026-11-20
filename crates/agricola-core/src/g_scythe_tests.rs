use super::*;
use crop_fields::SowSite;
use farm::{CellId, Crop, FarmPlan, Planting};
fn cell(n: u8) -> CellId {
    CellId::try_from(n).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("scythe-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..240 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command=actions.iter().find(|c|matches!(c,Command::FinishTiming{..}|Command::FinishAction{..})).cloned().or_else(||actions.iter().find(|c|matches!(c,Command::Place{space,..} if ["clay_pit","fishing","traveling_players","day_laborer","p5_clay_3","forest"].contains(&space.as_str()))).cloned()).or_else(||game.recommend()).expect("Scythe progresses");
        apply(game, command);
    }
    panic!("Scythe boundary absent");
}
fn activate(game: &mut Game, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &goods(&[(Good::Food, 100), (Good::Wood, 100), (Good::Stone, 100)]),
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}
fn fixture(extra: &[CardId]) -> Game {
    let seed = (0..100)
        .find(|&s| Game::new(s, 0).unwrap().round_order[0] == "sow_and_bake")
        .unwrap();
    let mut game = Game::new(seed, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Academic, CardId::Scythe]
            .into_iter()
            .chain(extra.iter().copied())
            .collect(),
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, CardId::Academic);
    activate(&mut game, CardId::Scythe);
    game
}
fn planted(paired: bool) -> farm::Farm {
    let farm = farm::Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3)],
        })
        .unwrap()
        .0;
    farm.plan(if paired {
        FarmPlan::SowWithScarecrow {
            plantings: vec![Planting {
                site: cell(2).into(),
                crop: Crop::Grain,
            }],
            cell: cell(2),
            smallholder: false,
        }
    } else {
        FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell(2).into(),
                crop: Crop::Grain,
            }],
        }
    })
    .unwrap()
    .0
}
fn plan(site: SowSite, crop: Crop) -> FarmPlan {
    FarmPlan::Sow {
        plantings: vec![Planting { site, crop }],
    }
}
#[test]
fn g_scythe_appends_to_selected_stack_preserving_identity_and_normal_bonuses() {
    let mut game = fixture(&[CardId::LiquidManure, CardId::Scarecrow]);
    game.state.players[0].farm = farm::Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3)],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Sheep, 4)]);
    activate(&mut game, CardId::LiquidManure);
    activate(&mut game, CardId::Scarecrow);
    game.state.players[0].farm = planted(true);
    let before = game.state.players[0].farm.clone();
    let old = before.field_stacks(cell(2));
    let sow = plan(
        SowSite::FarmStack {
            cell: cell(2),
            stack_index: 1,
        },
        Crop::Grain,
    );
    let (after, cost, outcome) = game.plan_farm_crop_body(0, &before, &sow, None).unwrap();
    let stacks = after.field_stacks(cell(2));
    assert_eq!(stacks[0], old[0]);
    assert_eq!(stacks[1].id, old[1].id);
    assert_eq!(stacks[1].count, 7);
    assert_eq!(cost, goods(&[(Good::Grain, 1)]));
    assert_eq!(outcome.unwrap().result.stacks.len(), 1);
    assert!(
        game.sow_sources(0, &sow)
            .iter()
            .any(|s| s.source.card() == CardId::Scythe)
    );
    let generated = game.legal_sow_plans(0, &goods(&[(Good::Grain, 3), (Good::Wood, 1)]), None);
    assert!(generated.contains(&sow));
    assert!(
        !generated
            .iter()
            .any(|p| p.scarecrow_cell() == Some(cell(2)))
    );
    assert!(generated.iter().all(|p| {
        p.sow_plantings()
            .unwrap()
            .iter()
            .filter(|p| p.site.farm_cell() == Ok(cell(2)))
            .count()
            <= 1
    }));
    let duplicate = FarmPlan::Sow {
        plantings: vec![
            Planting {
                site: SowSite::FarmStack {
                    cell: cell(2),
                    stack_index: 0,
                },
                crop: Crop::Grain,
            },
            Planting {
                site: SowSite::FarmStack {
                    cell: cell(2),
                    stack_index: 1,
                },
                crop: Crop::Grain,
            },
        ],
    };
    assert!(
        game.plan_farm_crop_body(0, &before, &duplicate, None)
            .is_err()
    );
    assert!(
        game.plan_farm_crop_body(
            0,
            &before,
            &plan(
                SowSite::FarmStack {
                    cell: cell(2),
                    stack_index: 0
                },
                Crop::Vegetable
            ),
            None
        )
        .is_err()
    );
    let forged = FarmPlan::SowWithScarecrow {
        plantings: vec![Planting {
            site: cell(2).into(),
            crop: Crop::Grain,
        }],
        cell: cell(2),
        smallholder: false,
    };
    assert!(game.plan_farm_crop_body(0, &before, &forged, None).is_err());
    assert_eq!(game.state.players[0].farm, before);
}
#[test]
fn g_scythe_uses_one_candidate_per_assignment_and_accepts_reverse_order() {
    let mut game = fixture(&[]);
    let cells = vec![cell(2), cell(3), cell(4)];
    game.state.players[0].farm = farm::Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: cells.clone(),
        })
        .unwrap()
        .0
        .plan(FarmPlan::Sow {
            plantings: cells
                .iter()
                .map(|&cell| Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                })
                .collect(),
        })
        .unwrap()
        .0;
    let stock = goods(&[(Good::Grain, 3)]);
    game.state.players[0].inventory = stock.clone();
    let plans = game.legal_sow_plans(0, &stock, None);
    let complete = plans
        .iter()
        .filter(|plan| matches!(plan, FarmPlan::Sow { plantings } if plantings.len() == 3))
        .collect::<Vec<_>>();
    assert_eq!(complete.len(), 1);
    let mut reversed = complete[0].sow_plantings().unwrap().to_vec();
    reversed.reverse();
    let reverse_plan = FarmPlan::Sow {
        plantings: reversed,
    };
    assert!(!plans.contains(&reverse_plan));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ChooseFarm { .. }))
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            player: 0,
            plan: reverse_plan,
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    for cell in cells {
        assert_eq!(game.state.players[0].farm.field_stacks(cell)[0].count, 6);
    }
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        0
    );
}

#[test]
fn g_scythe_bounded_domain_supports_direct_choices_and_restricted_grants() {
    let mut game = fixture(&[]);
    let cells: Vec<_> = (2..15).map(cell).collect();
    let initial: Vec<_> = cells
        .iter()
        .enumerate()
        .map(|(i, &cell)| Planting {
            site: cell.into(),
            crop: if i == 12 {
                Crop::Vegetable
            } else {
                Crop::Grain
            },
        })
        .collect();
    game.state.players[0].farm = farm::Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: cells.clone(),
        })
        .unwrap()
        .0
        .plan(FarmPlan::Sow { plantings: initial })
        .unwrap()
        .0;
    let stock = goods(&[(Good::Grain, 12), (Good::Vegetable, 1)]);
    game.state.players[0].inventory = stock.clone();

    let grant = cards::GrantedAction::Sow {
        maximum_plantings: Some(1),
        crop: Some(Crop::Vegetable),
    };
    let grant_choices = game.granted_farm_choices_for_stock(0, &grant, &stock);
    assert!(grant_choices.iter().any(|choice| matches!(
        &choice.plan,
        FarmPlan::Sow { plantings }
            if plantings.len() == 1
                && plantings[0].site == SowSite::FarmStack { cell: cells[12], stack_index: 0 }
                && plantings[0].crop == Crop::Vegetable
    )));
    assert!(grant_choices.iter().all(|choice| {
        choice
            .plan
            .sow_plantings()
            .is_some_and(|plantings| plantings.len() == 1 && plantings[0].crop == Crop::Vegetable)
    }));

    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Sow { .. },
                    ..
                }
            )
        })
    });
    let actions = game.legal_actions();
    let sow_count = actions
        .iter()
        .filter(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Sow { .. }
                        | FarmPlan::SowWithSmallholder { .. }
                        | FarmPlan::SowWithScarecrow { .. },
                    ..
                }
            )
        })
        .count();
    assert!(sow_count <= 512);
    let domain = game
        .observe(0)
        .unwrap()
        .sow_domain
        .expect("Scythe sow domain");
    assert!(domain.truncated);
    assert_eq!(domain.inventory, stock);
    assert!(domain.grant.is_none());
    assert_eq!(domain.sites.len(), 13);
    for (i, &cell) in cells.iter().enumerate() {
        let site = domain
            .sites
            .iter()
            .find(|site| {
                site.site
                    == SowSite::FarmStack {
                        cell,
                        stack_index: 0,
                    }
            })
            .expect("existing stack in the sow domain");
        assert_eq!(
            site.crops,
            vec![if i == 12 {
                Crop::Vegetable
            } else {
                Crop::Grain
            }]
        );
    }
    assert!(game.observe(1).unwrap().sow_domain.is_none());

    let command = |plan| Command::ChooseFarm {
        player: 0,
        plan,
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    let omitted = (1_u32..(1 << 12))
        .filter(|mask| mask.count_ones() > 1)
        .map(|mask| FarmPlan::Sow {
            plantings: cells[..12]
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, &cell)| Planting {
                    site: SowSite::FarmStack {
                        cell,
                        stack_index: 0,
                    },
                    crop: Crop::Grain,
                })
                .collect(),
        })
        .find(|plan| !actions.contains(&command(plan.clone())))
        .expect("some legal combinations omitted from the bounded list");
    let plantings = omitted.sow_plantings().unwrap().to_vec();
    let mut duplicate = plantings.clone();
    duplicate.push(plantings[0].clone());
    assert!(
        game.clone()
            .apply(
                "duplicate",
                command(FarmPlan::Sow {
                    plantings: duplicate
                })
            )
            .is_err()
    );
    let mut wrong_crop = plantings.clone();
    wrong_crop[0].crop = Crop::Vegetable;
    assert!(
        game.clone()
            .apply(
                "wrong-crop",
                command(FarmPlan::Sow {
                    plantings: wrong_crop
                })
            )
            .is_err()
    );
    apply(&mut game, command(omitted));
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game.observe(0).unwrap().sow_domain.is_none());
    for planting in &plantings {
        let cell = planting.site.farm_cell().unwrap();
        assert_eq!(game.state.players[0].farm.field_stacks(cell)[0].count, 6);
    }
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        12 - plantings.len() as u32
    );
}

#[test]
fn normal_sow_bounded_domain_preserves_each_seed_and_site_and_accepts_unlisted_plan() {
    let seed = (0..100)
        .find(|&seed| Game::new(seed, 0).unwrap().round_order[0] == "sow_and_bake")
        .unwrap();
    let mut game = Game::new(seed, 0).unwrap();
    let cells: Vec<_> = (2..15).map(cell).collect();
    game.state.players[0].farm = farm::Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: cells.clone(),
        })
        .unwrap()
        .0;
    let stock = goods(&[(Good::Grain, 13), (Good::Vegetable, 13)]);
    game.state.players[0].inventory = stock.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Sow { .. },
                    ..
                }
            )
        })
    });
    let actions = game.legal_actions();
    let sow_count = actions
        .iter()
        .filter(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Sow { .. }
                        | FarmPlan::SowWithSmallholder { .. }
                        | FarmPlan::SowWithScarecrow { .. },
                    ..
                }
            )
        })
        .count();
    assert!(sow_count <= 512);
    let domain = game
        .observe(0)
        .unwrap()
        .sow_domain
        .expect("ordinary sow domain");
    assert!(domain.truncated);
    assert_eq!(domain.inventory, stock);
    assert!(domain.grant.is_none());
    assert_eq!(domain.sites.len(), 13);
    assert!(game.observe(1).unwrap().sow_domain.is_none());
    let command = |plan| Command::ChooseFarm {
        player: 0,
        plan,
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    for &cell in &cells {
        for crop in [Crop::Grain, Crop::Vegetable] {
            assert!(actions.contains(&command(plan(cell.into(), crop))));
            assert!(
                domain
                    .sites
                    .iter()
                    .any(|candidate| candidate.site == SowSite::FarmCell { cell }
                        && candidate.crops.contains(&crop))
            );
        }
    }
    let omitted = (1_u32..(1 << 13))
        .filter(|mask| mask.count_ones() > 1)
        .map(|mask| FarmPlan::Sow {
            plantings: cells
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, &cell)| Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                })
                .collect(),
        })
        .find(|plan| !actions.contains(&command(plan.clone())))
        .expect("some legal combinations omitted from the bounded list");
    let plantings = omitted.sow_plantings().unwrap().to_vec();
    apply(&mut game, command(omitted));
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    for planting in &plantings {
        let cell = planting.site.farm_cell().unwrap();
        assert_eq!(game.state.players[0].farm.field_stacks(cell)[0].count, 3);
    }
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        13 - plantings.len() as u32
    );
    assert!(game.observe(0).unwrap().sow_domain.is_none());
}

#[test]
fn g_scythe_card_fields_and_room_preserve_stack_source_and_crop() {
    for (card, crop) in [
        (CardId::Acreage, Crop::Grain),
        (CardId::WinterGarden, Crop::Grain),
        (CardId::WinterGarden, Crop::Vegetable),
        (CardId::Forester, Crop::Wood),
    ] {
        let mut game = fixture(&[card]);
        activate(&mut game, card);
        let source = game.state.card_table.rule_source(0, card).unwrap();
        let old = game.state.players[0]
            .card_crops
            .sow(source, 0, crop, 0)
            .unwrap();
        let sow = plan(SowSite::Card { card, slot: 0 }, crop);
        let (_, cost, outcome) = game
            .plan_farm_crop_body(0, &game.state.players[0].farm, &sow, None)
            .unwrap();
        let outcome = outcome.unwrap();
        assert_eq!(outcome.result.stacks, vec![old]);
        assert_eq!(cost, goods(&[(crop.good(), 1)]));
        let stack = &outcome.card_crops.stacks()[&card][&0];
        assert_eq!(stack.source, source);
        assert_eq!(stack.count, 2 * crop.initial_count());
        assert!(
            game.legal_sow_plans(0, &goods(&[(crop.good(), 1)]), None)
                .contains(&sow)
        );
        let other = if crop == Crop::Grain {
            Crop::Vegetable
        } else {
            Crop::Grain
        };
        assert!(
            game.plan_farm_crop_body(
                0,
                &game.state.players[0].farm,
                &plan(SowSite::Card { card, slot: 0 }, other),
                None
            )
            .is_err()
        );
    }
}
#[test]
fn g_scythe_empty_only_grant_and_absent_live_source_reject_resow() {
    let mut game = fixture(&[]);
    game.state.players[0].farm = planted(false);
    let sow = plan(
        SowSite::FarmStack {
            cell: cell(2),
            stack_index: 0,
        },
        Crop::Grain,
    );
    let grant = cards::GrantedAction::SowReducedGrain;
    assert!(
        game.plan_farm_crop_body(0, &game.state.players[0].farm, &sow, Some(&grant))
            .is_err()
    );
    assert!(
        !game
            .legal_sow_plans(0, &goods(&[(Good::Grain, 1)]), Some(&grant))
            .contains(&sow)
    );
    let mut no_source = Game::new(7, 0).unwrap();
    no_source.state.players[0].farm = planted(false);
    assert!(
        no_source
            .plan_farm_crop_body(0, &no_source.state.players[0].farm, &sow, None)
            .is_err()
    );
}
#[test]
fn g_scythe_actual_resow_receipt_payment_save_retry_undo_and_public_stack_choice() {
    let mut game = fixture(&[]);
    game.state.players[0].farm = planted(true);
    game.state.players[0].inventory = goods(&[(Good::Grain, 1)]);
    let checkpoint = game.state.clone();
    let before = game.state.players[0].farm.field_stacks(cell(2)).to_vec();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    let command = Command::ChooseFarm {
        player: 0,
        plan: plan(
            SowSite::FarmStack {
                cell: cell(2),
                stack_index: 1,
            },
            Crop::Grain,
        ),
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(&mut game, |g| g.legal_actions().contains(&command));
    let public = game.record_decision(&command).unwrap().unwrap();
    let encoded = serde_json::to_string(&public).unwrap();
    assert!(encoded.contains("stack_index"));
    assert_eq!(
        serde_json::from_str::<record::RecordDecision>(&encoded)
            .unwrap()
            .resolve(&game)
            .unwrap(),
        command
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let result = game.apply("scythe-resow", command.clone()).unwrap();
    assert_eq!(game.apply("scythe-resow", command.clone()).unwrap(), result);
    assert_eq!(saved.apply("scythe-resow", command).unwrap(), result);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game == saved);
    let after = game.state.players[0].farm.field_stacks(cell(2));
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1].id, before[1].id);
    assert_eq!(after[1].count, 6);
    assert!(game.state.players[0].inventory.is_empty());
    let mut undo = game.clone();
    apply(&mut undo, Command::Undo { player: 0 });
    assert!(undo.state == checkpoint);
}
