//! Classic action-plough entitlement and operation boundaries.
use super::*;
use crate::farm::{CellId, FarmPlan};

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("plough-{}", game.ledger.len()), command)
        .unwrap();
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    crate::e_crop_tests::drive(game, stop);
}
fn fixture() -> Game {
    fixture_for(0)
}
fn fixture_for(player: usize) -> Game {
    fixture_with_improvements(player, [CardId::RidingPlough, CardId::TurnwrestPlow])
}
fn fixture_with_improvements(player: usize, improvements: [CardId; 2]) -> Game {
    let mut game = Game::new(7, player).unwrap();
    let owned = [
        CardId::Woodcutter,
        CardId::Greengrocer,
        CardId::Undergardener,
        improvements[0],
        improvements[1],
        CardId::Rake,
        CardId::FieldWatchman,
    ];
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == player {
            owned.into_iter().chain([CardId::MadonnaStatue]).collect()
        } else {
            vec![]
        }
    }))
    .unwrap();
    for card in owned {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                player,
                card,
                &goods(&[(Good::Food, 100), (Good::Wood, 100), (Good::Stone, 100)]),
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
    game.state.players[player].inventory = goods(&[(Good::Grain, 4)]);
    crate::schedule_round_space_for_test(&mut game, "plow_and_sow");
    if !game.state.spaces.iter().any(|s| s.id == "plow_and_sow") {
        game.state.spaces.push(round_space("plow_and_sow"));
    }
    game
}
fn start(game: &mut Game, space: &str) {
    crate::schedule_round_space_for_test(game, space);
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        },
    );
    drive(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
}
fn command(card: Option<CardId>, cells: &[u8]) -> Command {
    Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_substitution: None,
        wood_carver: None,
        renovation_cost: None,
        player: 0,
        room_costs: vec![],
        plan: FarmPlan::Plow {
            source: card.map_or(PlowSource::Ordinary, |card| PlowSource::Card { card }),
            cells: cells
                .iter()
                .map(|&c| CellId::try_from(c).unwrap())
                .collect(),
        },
    }
}
#[test]
fn dwelling_mound_requotes_food_for_every_field_before_plow_use() {
    let mut game = fixture_with_improvements(0, [CardId::RidingPlough, CardId::DwellingMound]);
    game.state.players[0].inventory.insert(Good::Food, 1);
    start(&mut game, "plow_field");
    let multi = command(Some(CardId::RidingPlough), &[2, 3]);
    let ordinary = command(None, &[2]);
    let Command::ChooseFarm { plan, .. } = &ordinary else {
        unreachable!()
    };
    let grant = cards::GrantedAction::Plow {
        maximum_fields: 1,
        cost: goods(&[(Good::Food, 2)]),
    };
    assert_eq!(
        game.quote_farm_cost(
            0,
            &game.state.players[0].farm,
            plan,
            &[],
            None,
            farm_actions::FarmCostContext {
                grant: Some(&grant),
                ..Default::default()
            }
        )
        .unwrap(),
        goods(&[(Good::Food, 3)])
    );
    let drawn = cards::GrantedAction::DevelopFarmCell {
        cell: CellId::try_from(2).unwrap(),
    };
    assert_eq!(
        game.quote_farm_cost(
            0,
            &game.state.players[0].farm,
            plan,
            &[],
            None,
            farm_actions::FarmCostContext {
                grant: Some(&drawn),
                ..Default::default()
            }
        )
        .unwrap(),
        goods(&[(Good::Food, 1)])
    );
    assert!(!game.legal_actions().contains(&multi));
    assert!(game.legal_actions().contains(&ordinary));
    let before = game.clone();
    assert!(game.apply("unfunded-plow", multi.clone()).is_err());
    assert!(game == before);
    game.state.players[0].inventory.insert(Good::Food, 2);
    assert!(game.legal_actions().contains(&multi));
    apply(&mut game, multi);
    drive(&mut game, |g| g.state.pending.is_none());
    assert_eq!(game.state.players[0].farm.fields().len(), 2);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
}

#[test]
fn rotherham_plow_offers_separated_pairs_connected_to_the_existing_fields() {
    let card = CardId::RotherhamPlow;
    let mut game = fixture_with_improvements(0, [card, CardId::RidingPlough]);
    let actor = &mut game.state.players[0];
    actor.farm = actor
        .farm
        .plan(FarmPlan::Plow {
            cells: vec![CellId::try_from(7).unwrap()],
            source: PlowSource::Ordinary,
        })
        .unwrap()
        .0;
    let mut other = game.clone();
    start(&mut other, "plow_and_sow");
    assert!(
        !other
            .legal_actions()
            .contains(&command(Some(card), &[6, 8]))
    );
    start(&mut game, "plow_field");
    let separated = command(Some(card), &[6, 8]);
    assert!(game.legal_actions().contains(&separated));
    assert!(
        game.apply("diagonal-rotherham", command(Some(card), &[2, 6]))
            .is_err()
    );
    assert!(
        game.apply("single-rotherham", command(Some(card), &[8]))
            .is_err()
    );
    apply(&mut game, separated);
    drive(&mut game, |g| g.state.pending.is_none());
    assert_eq!(game.state.players[0].farm.fields().len(), 3);
    assert!(game.upgraded_plow_plans(0,"plow_field").iter().any(|plan|matches!(plan,FarmPlan::Plow{source:PlowSource::Card{card:source},..} if *source==card)));
}

#[test]
fn iron_plow_grants_optional_sowing_only_after_its_one_ordinary_plow_upgrade() {
    let card = CardId::IronPlow;
    let mut game = fixture_with_improvements(0, [card, CardId::RidingPlough]);
    let mut other_space = game.clone();
    start(&mut other_space, "plow_and_sow");
    assert!(
        !other_space
            .legal_actions()
            .contains(&command(Some(card), &[2, 3]))
    );
    start(&mut game, "plow_field");
    let mut ordinary = game.clone();
    apply(&mut ordinary, command(None, &[2]));
    drive(&mut ordinary, |game| game.state.pending.is_none());
    assert!(ordinary.upgraded_plow_plans(0, "plow_field").iter().any(|plan| matches!(plan, FarmPlan::Plow { source: PlowSource::Card { card: source }, .. } if *source == card)));
    let plow = command(Some(card), &[2, 3]);
    assert!(game.legal_actions().contains(&plow));
    apply(&mut game, plow);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == card)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "field-plow");
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == card)
        .unwrap()
        .key;
    let mut decline = game.clone();
    apply(&mut decline, Command::FinishTiming { player: 0 });
    drive(&mut decline, |game| game.state.pending.is_none());
    assert_eq!(decline.state.players[0].farm.empty_fields().len(), 2);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    drive(&mut game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
        })
    });
    let sow = Command::ChooseFarm {
        player: 0,
        room_costs: vec![],
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_substitution: None,
        wood_carver: None,
        renovation_cost: None,
        plan: FarmPlan::Sow {
            plantings: [2, 3]
                .into_iter()
                .map(|index| farm::Planting {
                    site: CellId::try_from(index).unwrap().into(),
                    crop: farm::Crop::Grain,
                })
                .collect(),
        },
    };
    assert!(game.legal_actions().contains(&sow));
    apply(&mut game, sow);
    drive(&mut game, |game| game.state.pending.is_none());
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 2);
    assert_eq!(
        game.state.players[0]
            .farm
            .planted_field_count(farm::Crop::Grain),
        2
    );
    assert!(!game.upgraded_plow_plans(0, "plow_field").iter().any(|plan| matches!(plan, FarmPlan::Plow { source: PlowSource::Card { card: source }, .. } if *source == card)));
}

#[test]
fn e_action_ploughs_candidates_expose_one_selected_card_and_three_connected_fields() {
    let mut game = fixture();
    start(&mut game, "plow_field");
    for card in [CardId::RidingPlough, CardId::TurnwrestPlow] {
        for cells in [vec![2], vec![2, 3], vec![2, 3, 4]] {
            assert!(
                game.legal_actions().contains(&command(Some(card), &cells)),
                "card {card}, {cells:?}"
            );
        }
    }
    assert!(game.legal_actions().contains(&command(None, &[2])));
    assert!(!game.legal_actions().contains(&command(None, &[2, 3])));
    for (card, cells) in [
        (None, vec![2, 3]),
        (Some(CardId::RidingPlough), vec![2, 3, 4, 9]),
        (Some(CardId::RidingPlough), vec![2, 4]),
        (Some(CardId::RidingPlough), vec![2, 2]),
        (Some(CardId::Rake), vec![2, 3]),
    ] {
        let before = game.clone();
        assert!(game.apply("invalid-plough", command(card, &cells)).is_err());
        assert_eq!(game, before);
    }
    apply(&mut game, command(Some(CardId::TurnwrestPlow), &[2, 3, 4]));
    drive(&mut game, |g| g.state.pending.is_none());
    assert_eq!(game.state.players[0].farm.fields().len(), 3);
    let fact = game
        .state
        .trace
        .iter()
        .find(|e| e.stage == Stage::FarmBody)
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert_eq!(
        fact.plan,
        match command(Some(CardId::TurnwrestPlow), &[2, 3, 4]) {
            Command::ChooseFarm { plan, .. } => plan,
            _ => unreachable!(),
        }
    );
}
fn usage(game: &Game, card: CardId) -> u64 {
    let activation = game.state.card_table.activation(card).unwrap().event_id;
    game.state
        .plow_uses
        .get(&activation)
        .map_or(0, |uses| uses.values().map(|&count| u64::from(count)).sum())
}
fn next_turn(game: &mut Game, space: &str) {
    game.state.current_player = Some(0);
    game.state.players[0].workers = vec![None, None];
    start(game, space);
}
fn finish(game: &mut Game) {
    drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn e_action_ploughs_use_limits_are_per_card_and_ordinary_preserves_them() {
    let mut game = fixture();
    start(&mut game, "plow_field");
    apply(&mut game, command(None, &[2]));
    finish(&mut game);
    assert_eq!(usage(&game, CardId::RidingPlough), 0);
    assert_eq!(usage(&game, CardId::TurnwrestPlow), 0);
    next_turn(&mut game, "plow_field");
    apply(&mut game, command(Some(CardId::TurnwrestPlow), &[3, 4]));
    finish(&mut game);
    assert_eq!(usage(&game, CardId::TurnwrestPlow), 1);
    assert_eq!(usage(&game, CardId::RidingPlough), 0);
    next_turn(&mut game, "plow_and_sow");
    assert!(game.legal_actions().iter().all(|c| !matches!(c,Command::ChooseFarm{plan:FarmPlan::Plow{source:PlowSource::Card{card},..},..} if *card==CardId::TurnwrestPlow)));
    let selected = command(Some(CardId::RidingPlough), &[7, 8]);
    game.apply("plough-retry", selected.clone()).unwrap();
    let accepted = game.clone();
    game.apply("plough-retry", selected).unwrap();
    assert_eq!(game, accepted);
    assert_eq!(
        usage(&game, CardId::RidingPlough),
        0,
        "selection does not consume a use"
    );
    let mut game: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    assert_eq!(usage(&game, CardId::RidingPlough), 1);
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            room_costs: vec![],
            plan: FarmPlan::Sow {
                plantings: [7, 8]
                    .into_iter()
                    .map(|cell| crate::farm::Planting {
                        site: CellId::try_from(cell).unwrap().into(),
                        crop: crate::farm::Crop::Grain,
                    })
                    .collect(),
            },
        },
    );
    finish(&mut game);
    assert_eq!(
        game.state.players[0]
            .farm
            .planted_field_count(crate::farm::Crop::Grain),
        2
    );
    assert_eq!(usage(&game, CardId::RidingPlough), 1);
    next_turn(&mut game, "plow_field");
    apply(&mut game, command(Some(CardId::RidingPlough), &[9, 12]));
    finish(&mut game);
    assert_eq!(usage(&game, CardId::RidingPlough), 2);
    next_turn(&mut game, "plow_field");
    let before = game.clone();
    assert!(
        game.apply(
            "spent-plough",
            command(Some(CardId::RidingPlough), &[13, 14])
        )
        .is_err()
    );
    assert_eq!(game, before);
    assert!(game.legal_actions().iter().all(|c| !matches!(
        c,
        Command::ChooseFarm {
            plan: FarmPlan::Plow {
                source: PlowSource::Card { .. },
                ..
            },
            ..
        }
    )));
    assert!(game.legal_actions().iter().any(|c| matches!(
        c,
        Command::ChooseFarm {
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                ..
            },
            ..
        }
    )));
}
fn return_ploughs(game: &mut Game, cards: Vec<CardId>) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::MadonnaStatue,
            &game.state.players[0].inventory,
            CostChoice::ReturnImprovements { cards },
            None,
            game.state.round,
        )
        .unwrap();
    let id = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, id).unwrap();
}
#[test]
fn e_action_ploughs_reject_stale_activation_and_returned_cards_without_changes() {
    let mut game = fixture();
    start(&mut game, "plow_field");
    apply(&mut game, command(Some(CardId::RidingPlough), &[2, 3]));
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::FarmBody)
    });
    let activation = game
        .state
        .card_table
        .activation(CardId::RidingPlough)
        .unwrap()
        .event_id;
    let fact = game.state.pending.as_ref().unwrap().farm_fact().unwrap();
    assert_eq!(fact.plow_source.unwrap().activation_event_id, activation);
    let mut blocked = game.clone();
    blocked.state.players[0].farm = blocked.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![CellId::try_from(2).unwrap()],
        })
        .unwrap()
        .0;
    let blocked_before = blocked.clone();
    assert!(
        blocked
            .apply("geometry-changed-before-body", Command::Advance)
            .is_err()
    );
    assert_eq!(blocked, blocked_before);
    assert_eq!(usage(&blocked, CardId::RidingPlough), 0);
    let mut stale = game.clone();
    if let FarmStep::Operation { fact, .. } =
        &mut stale.state.pending.as_mut().unwrap().farm_steps[0]
    {
        fact.plow_source.as_mut().unwrap().activation_event_id += 100;
    }
    let before = stale.clone();
    assert!(stale.apply("stale-source", Command::Advance).is_err());
    assert_eq!(stale, before);
    return_ploughs(&mut game, vec![CardId::RidingPlough, CardId::TurnwrestPlow]);
    let before = game.clone();
    assert!(game.apply("returned-source", Command::Advance).is_err());
    assert_eq!(game, before);
    assert!(game.state.players[0].farm.fields().is_empty());
    assert!(!game.state.plow_uses.contains_key(&activation));
    assert!(game.upgraded_plow_plans(0, "plow_field").is_empty());
}
#[test]
fn e_action_ploughs_granted_plow_retains_exactly_one_ordinary_field() {
    let mut game = fixture();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::FieldWatchman)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::FieldWatchman)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    assert!(
        game.legal_actions()
            .iter()
            .filter_map(|command| match command {
                Command::ChooseFarm {
                    plan: FarmPlan::Plow { source, cells },
                    ..
                } => Some((source, cells)),
                _ => None,
            })
            .all(|(source, cells)| *source == PlowSource::Ordinary && cells.len() == 1)
    );
    for selected in [
        command(None, &[2, 3]),
        command(Some(CardId::RidingPlough), &[2]),
        command(Some(CardId::TurnwrestPlow), &[2, 3]),
    ] {
        let before = game.clone();
        assert!(game.apply("invalid-granted-upgrade", selected).is_err());
        assert_eq!(game, before);
    }
    apply(&mut game, command(None, &[2]));
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.fields().len(), 1);
    assert_eq!(usage(&game, CardId::RidingPlough), 0);
    assert_eq!(usage(&game, CardId::TurnwrestPlow), 0);
}
#[test]
fn e_action_ploughs_rake_counts_current_owned_ploughs_after_madonna_return() {
    for improvements in [
        [CardId::RidingPlough, CardId::TurnwrestPlow],
        [CardId::StumpJumpPlow, CardId::Ladder],
    ] {
        let mut game = fixture_with_improvements(0, improvements);
        let fields = [2, 3, 4, 7, 8]
            .into_iter()
            .map(|c| CellId::try_from(c).unwrap())
            .collect();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: fields,
            })
            .unwrap()
            .0;
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            0,
            "owned ploughs require six fields for Rake"
        );
        return_ploughs(&mut game, improvements.into());
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            4,
            "Madonna two printed points plus Rake two bonus points"
        );
        assert_eq!(game.state.players[0].farm.fields().len(), 5);
    }
}

#[test]
fn e_action_ploughs_explicit_one_field_consumes_only_the_selected_card() {
    let mut game = fixture();
    start(&mut game, "plow_field");
    apply(&mut game, command(Some(CardId::TurnwrestPlow), &[2]));
    finish(&mut game);
    assert_eq!(usage(&game, CardId::TurnwrestPlow), 1);
    assert_eq!(usage(&game, CardId::RidingPlough), 0);
    next_turn(&mut game, "plow_field");
    apply(&mut game, command(None, &[3]));
    finish(&mut game);
    assert_eq!(usage(&game, CardId::TurnwrestPlow), 1);
    assert_eq!(usage(&game, CardId::RidingPlough), 0);
    next_turn(&mut game, "plow_field");
    apply(&mut game, command(Some(CardId::RidingPlough), &[4]));
    finish(&mut game);
    assert_eq!(usage(&game, CardId::TurnwrestPlow), 1);
    assert_eq!(usage(&game, CardId::RidingPlough), 1);
    let riding = game
        .state
        .card_table
        .activation(CardId::RidingPlough)
        .unwrap()
        .event_id;
    let turnwrest = game
        .state
        .card_table
        .activation(CardId::TurnwrestPlow)
        .unwrap()
        .event_id;
    return_ploughs(&mut game, vec![CardId::RidingPlough, CardId::TurnwrestPlow]);
    assert!(game.upgraded_plow_plans(0, "plow_field").is_empty());
    assert_eq!(
        game.state
            .plow_uses
            .get(&riding)
            .and_then(|uses| uses.get(&0)),
        Some(&1)
    );
    assert_eq!(
        game.state
            .plow_uses
            .get(&turnwrest)
            .and_then(|uses| uses.get(&0)),
        Some(&1)
    );
}

#[test]
fn e_action_ploughs_nonzero_owner_isolates_sources_and_usage() {
    let mut game = fixture_for(3);
    let other_farm = game.state.players[0].farm.clone();
    assert!(game.upgraded_plow_plans(0, "plow_field").is_empty());
    apply(
        &mut game,
        Command::Place {
            player: 3,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let choice = Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_substitution: None,
        wood_carver: None,
        renovation_cost: None,
        player: 3,
        room_costs: vec![],
        plan: FarmPlan::Plow {
            source: PlowSource::Card {
                card: CardId::RidingPlough,
            },
            cells: [2, 3]
                .into_iter()
                .map(|cell| CellId::try_from(cell).unwrap())
                .collect(),
        },
    };
    assert!(game.legal_actions_for(3).unwrap().contains(&choice));
    let mut wrong = choice.clone();
    if let Command::ChooseFarm { player, .. } = &mut wrong {
        *player = 0;
    }
    let before = game.clone();
    assert!(game.apply("wrong-plough-owner", wrong).is_err());
    assert_eq!(game, before);
    apply(&mut game, choice);
    finish(&mut game);
    assert_eq!(game.state.players[3].farm.fields().len(), 2);
    assert_eq!(game.state.players[0].farm, other_farm);
    assert_eq!(usage(&game, CardId::RidingPlough), 1);
    assert_eq!(usage(&game, CardId::TurnwrestPlow), 0);
}

fn i_card(id: u32) -> CardId {
    CardId::try_from(id).unwrap()
}
fn i_fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let owned = [
        vec![CardId::Woodcutter, i_card(101063), i_card(101068)],
        vec![i_card(101070)],
        vec![],
        vec![],
        vec![],
    ];
    let mut hands = owned.clone();
    hands[0].push(CardId::MadonnaStatue);
    game.state.card_table = CardTable::new(hands).unwrap();
    for (owner, hand) in owned.iter().enumerate() {
        for &card in hand {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    owner,
                    card,
                    &goods(&[(Good::Wood, 100), (Good::Food, 100)]),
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
    }
    game.state.players[2].inventory = goods(&[(Good::Food, 2)]);
    game.state.players[3].inventory.clear();
    game.state.spaces.push(round_space("plow_and_sow"));
    game
}
#[test]
fn i_action_ploughs_classic_registration_and_allowed_spaces() {
    for (id, wood, occ) in [(101063, 2, 1), (101068, 2, 0), (101070, 1, 0)] {
        let d = cards::card(i_card(id)).expect("classic I plough registered");
        assert_eq!(
            d.cost,
            cards::CardCost::Resources {
                goods: goods(&[(Good::Wood, wood)])
            }
        );
        assert_eq!(d.printed_points, 0);
        assert_eq!(
            d.prerequisite,
            if occ == 0 {
                cards::Prerequisite::None
            } else {
                cards::Prerequisite::Occupations { minimum: occ }
            }
        );
    }
    let game = i_fixture();
    assert!(game.upgraded_plow_plans(0, "plow_field").iter().any(
        |p| matches!(p,FarmPlan::Plow{source:PlowSource::Card{card},..} if *card == i_card(101063))
    ));
    assert!(!game.upgraded_plow_plans(0, "plow_and_sow").iter().any(
        |p| matches!(p,FarmPlan::Plow{source:PlowSource::Card{card},..} if *card == i_card(101063))
    ));
    assert!(!game.upgraded_plow_plans(2, "plow_field").is_empty());
    assert!(game.upgraded_plow_plans(3, "plow_field").is_empty());
}
#[test]
fn i_action_ploughs_shared_harrow_success_transfers_food_and_is_per_player() {
    let mut game = i_fixture();
    game.state.current_player = Some(2);
    game.state.players[0].workers = vec![None, None];
    let turn_start = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 2,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let mut chosen = command(Some(i_card(101068)), &[2, 3]);
    if let Command::ChooseFarm { player, .. } = &mut chosen {
        *player = 2;
    }
    assert!(game.legal_actions().contains(&chosen));
    let before = game.clone();
    let mut invalid = chosen.clone();
    if let Command::ChooseFarm {
        plan: FarmPlan::Plow { cells, .. },
        ..
    } = &mut invalid
    {
        cells.push(CellId::try_from(0).unwrap());
    }
    assert!(game.apply("bad-shared-harrow", invalid).is_err());
    assert_eq!(game, before);
    game.apply("shared-harrow", chosen.clone()).unwrap();
    let prepared = game.clone();
    game.apply("shared-harrow", chosen.clone()).unwrap();
    assert_eq!(game, prepared);
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::FarmAfter)
    });
    let mut undone = game.clone();
    undone
        .apply("undo-shared-harrow", Command::Undo { player: 2 })
        .unwrap();
    assert_eq!(undone.state, turn_start);
    finish(&mut game);
    let completed = game.clone();
    game.apply("shared-harrow", chosen).unwrap();
    assert_eq!(game, completed);
    assert_eq!(game.state.players[2].farm.fields().len(), 2);
    assert_eq!(
        game.state.players[2]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    assert!(!game.upgraded_plow_plans(0, "plow_field").is_empty());
    game.state.players[2].inventory = goods(&[(Good::Food, 10)]);
    assert!(game.upgraded_plow_plans(2, "plow_field").is_empty());
    game.state.players[3].inventory = goods(&[(Good::Food, 2)]);
    assert!(!game.upgraded_plow_plans(3, "plow_and_sow").is_empty());
}

#[test]
fn i_action_ploughs_punner_other_actor_grant_preserves_worker_and_source() {
    let mut game = i_fixture();
    start(&mut game, "plow_field");
    apply(&mut game, command(Some(CardId::MoldboardPlough), &[2, 3]));
    for _ in 0..100 {
        if game
            .timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Punner))
        {
            break;
        }
        let advance = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::Advance))
            .expect("Punner reaction before turn ends");
        apply(&mut game, advance);
    }
    let timing = game.timing_observation().unwrap();
    let original_work_turn = game.state.pending.as_ref().unwrap().work_turn_event_id;
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::Punner)
        .unwrap()
        .key;
    assert_eq!(game.decision_player(), Some(1));
    let saved = serde_json::to_string(&game).unwrap();
    let mut game: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(serde_json::to_string(&game).unwrap(), saved);
    apply(&mut game, Command::ChooseEffect { player: 1, key });
    assert!(game.legal_actions().iter().any(|c| matches!(c,Command::ChooseFarm{player:1,plan:FarmPlan::Plow{source:PlowSource::Ordinary,cells},..} if cells.len()==1)));
    assert!(game.legal_actions().iter().all(|c| !matches!(
        c,
        Command::ChooseFarm {
            plan: FarmPlan::Plow {
                source: PlowSource::Card { .. },
                ..
            },
            ..
        }
    )));
    let choose = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c, Command::ChooseFarm { .. }))
        .unwrap();
    game.apply("punner-field", choose.clone()).unwrap();
    let prepared = game.clone();
    game.apply("punner-field", choose).unwrap();
    assert_eq!(game, prepared);
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.fields().len(), 2);
    assert_eq!(game.state.players[1].farm.fields().len(), 1);
    assert_eq!(
        game.state.players[0].workers[0].as_deref(),
        Some("plow_field")
    );
    assert!(game.state.players[1].workers.iter().all(Option::is_none));
    let grant = game
        .state
        .trace
        .iter()
        .find(|e| e.space == "farm_grant" && e.farm.as_ref().is_some_and(|f| f.result.is_some()))
        .unwrap();
    assert_eq!(grant.actor, 1);
    assert_eq!(grant.work_turn.event_id, original_work_turn);
    assert_eq!(grant.farm.as_ref().unwrap().plow_source, None);
}
#[test]
fn i_action_ploughs_punner_ignores_one_field_and_self_use() {
    for (actor, count) in [(0, 1), (1, 2)] {
        let mut game = i_fixture();
        // Punner's owner may borrow Harrow, but must not react to their own use.
        game.state.current_player = Some(actor);
        apply(
            &mut game,
            Command::Place {
                player: actor,
                worker: 0,
                space: "plow_field".into(),
            },
        );
        drive(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        let mut selected = command(Some(CardId::Harrow), &[2, 3][..count]);
        if let Command::ChooseFarm { player, .. } = &mut selected {
            *player = actor;
        }
        apply(&mut game, selected);
        finish(&mut game);
        assert_eq!(
            game.state.players[1].farm.fields().len(),
            if actor == 1 { 2 } else { 0 }
        );
        assert!(!game.state.trace.iter().any(|e| e.space == "farm_grant"));
    }
}

#[test]
fn i_action_ploughs_moldboard_two_uses_harrow_owner_one_and_shared_quotes_stale() {
    let mut game = i_fixture();
    start(&mut game, "plow_field");
    for (card, cells) in [
        (CardId::MoldboardPlough, vec![2, 3]),
        (CardId::MoldboardPlough, vec![4, 9]),
        (CardId::Harrow, vec![7, 8]),
    ] {
        if game.state.pending.is_none() {
            next_turn(&mut game, "plow_field");
        }
        apply(&mut game, command(Some(card), &cells));
        finish(&mut game);
    }
    assert!(game.upgraded_plow_plans(0, "plow_field").is_empty());
    assert!(!game.upgraded_plow_plans(2, "plow_field").is_empty());
    game.state.current_player = Some(2);
    game.state.players[0].workers = vec![None, None];
    apply(
        &mut game,
        Command::Place {
            player: 2,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let mut selected = command(Some(CardId::Harrow), &[2, 3]);
    if let Command::ChooseFarm { player, .. } = &mut selected {
        *player = 2;
    }
    apply(&mut game, selected);
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::FarmBody)
    });
    let source = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .farm_fact()
        .unwrap()
        .plow_source
        .unwrap();
    assert_eq!(
        (source.owner, source.acting_player, source.food_fee),
        (0, 2, 2)
    );
    let prepared = game.clone();
    game.state.players[2].inventory = goods(&[(Good::Food, 1)]);
    let before = game.clone();
    assert!(game.apply("shared-fee-gone", Command::Advance).is_err());
    assert_eq!(game, before);
    let mut stale = prepared.clone();
    stale
        .state
        .pending
        .as_mut()
        .unwrap()
        .farm_steps
        .iter_mut()
        .for_each(|step| {
            if let FarmStep::Operation { fact, .. } = step
                && let Some(source) = fact.plow_source.as_mut()
            {
                source.owner = 3;
            }
        });
    let before = stale.clone();
    assert!(stale.apply("shared-owner-stale", Command::Advance).is_err());
    assert_eq!(stale, before);
    let mut returned = prepared;
    return_ploughs(&mut returned, vec![CardId::Harrow, CardId::MoldboardPlough]);
    let before = returned.clone();
    assert!(returned.apply("shared-returned", Command::Advance).is_err());
    assert_eq!(returned, before);
}
